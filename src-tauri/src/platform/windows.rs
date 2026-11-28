use crate::model::{KillRequest, KillResult, PortRecord, ProcessDetail};
use crate::risk;
use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::size_of;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::sync::Once;
use windows::core::{BSTR, PCWSTR, PWSTR, VARIANT};
use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, ERROR_ACCESS_DENIED};
use windows::Win32::NetworkManagement::IpHelper::{
    GetExtendedTcpTable, GetExtendedUdpTable, MIB_TCP6ROW_OWNER_PID, MIB_TCP6TABLE_OWNER_PID,
    MIB_TCPROW_OWNER_PID, MIB_TCPTABLE_OWNER_PID, MIB_UDP6ROW_OWNER_PID, MIB_UDP6TABLE_OWNER_PID,
    MIB_UDPROW_OWNER_PID, MIB_UDPTABLE_OWNER_PID, TCP_TABLE_OWNER_PID_ALL, UDP_TABLE_OWNER_PID,
};
use windows::Win32::Networking::WinSock::{AF_INET, AF_INET6};
use windows::Win32::Security::{
    AdjustTokenPrivileges, GetTokenInformation, LookupPrivilegeValueW, TokenElevation,
    LUID_AND_ATTRIBUTES, SE_PRIVILEGE_ENABLED, TOKEN_ADJUST_PRIVILEGES, TOKEN_ELEVATION,
    TOKEN_PRIVILEGES, TOKEN_QUERY,
};
use windows::Win32::Storage::FileSystem::QueryDosDeviceW;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoSetProxyBlanket, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
    EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE,
};
use windows::Win32::System::Diagnostics::Debug::ReadProcessMemory;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::ProcessStatus::{
    K32GetModuleFileNameExW, K32GetProcessImageFileNameW,
};
use windows::Win32::System::Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE};
use windows::Win32::System::Services::{
    CloseServiceHandle, EnumServicesStatusExW, OpenSCManagerW, OpenServiceW, QueryServiceConfigW,
    ENUM_SERVICE_STATUS_PROCESSW, SC_ENUM_PROCESS_INFO, SC_MANAGER_CONNECT,
    SC_MANAGER_ENUMERATE_SERVICE, SERVICE_QUERY_CONFIG, SERVICE_STATE_ALL, SERVICE_WIN32,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetProcessTimes, IsWow64Process, OpenProcess, OpenProcessToken,
    QueryFullProcessImageNameW, TerminateProcess, PROCESS_NAME_NATIVE, PROCESS_NAME_WIN32,
    PROCESS_QUERY_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
    PROCESS_VM_READ,
};
use windows::Win32::System::Wmi::{
    IWbemClassObject, IWbemLocator, WbemLocator, WBEM_FLAG_FORWARD_ONLY,
    WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_INFINITE,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

#[link(name = "ntdll")]
extern "system" {
    fn NtQueryInformationProcess(
        process_handle: HANDLE,
        process_information_class: u32,
        process_information: *mut c_void,
        process_information_length: u32,
        return_length: *mut u32,
    ) -> i32;
}

const PROCESS_BASIC_INFORMATION: u32 = 0;
const PROCESS_WOW64_INFORMATION: u32 = 26;
const PROCESS_COMMAND_LINE_INFORMATION: u32 = 60;

struct ProcInfo {
    name: String,
    path: Option<String>,
}

pub fn list_ports() -> Result<Vec<PortRecord>, String> {
    enable_debug_privilege();
    let procs = snapshot_processes();
    let mut rows = Vec::new();
    collect_tcp4(&procs, &mut rows)?;
    collect_tcp6(&procs, &mut rows)?;
    collect_udp4(&procs, &mut rows)?;
    collect_udp6(&procs, &mut rows)?;
    for (i, row) in rows.iter_mut().enumerate() {
        row.id = format!("{}#{i}", row.id);
    }
    Ok(rows)
}

pub fn kill_process(req: KillRequest) -> KillResult {
    let pid = req.pid;
    if pid == 0 {
        return KillResult::err(pid, "not_found", "该条目没有可结束的进程");
    }

    let name = snapshot_processes()
        .get(&pid)
        .map(|p| p.name.clone())
        .unwrap_or_default();

    if risk::is_hard_protected(pid, &name) {
        return KillResult::err(
            pid,
            "protected",
            format!("已保护系统进程 {name} (PID {pid})，拒绝结束"),
        );
    }

    if risk::is_system_name(&name) && !req.force {
        return KillResult::err(
            pid,
            "protected",
            format!("{name} 为系统进程，需确认风险后再结束"),
        );
    }

    let port_hint = if req.ports.is_empty() {
        String::new()
    } else {
        format!(
            "（端口 {}）",
            req.ports
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(", ")
        )
    };

    unsafe {
        match OpenProcess(PROCESS_TERMINATE, false, pid) {
            Ok(handle) => {
                let ok = TerminateProcess(handle, 1).is_ok();
                let _ = CloseHandle(handle);
                if ok {
                    KillResult {
                        ok: true,
                        pid,
                        code: "killed".into(),
                        message: format!("已结束进程 PID {pid}{port_hint}"),
                    }
                } else {
                    KillResult::err(pid, "busy", format!("结束 PID {pid} 失败"))
                }
            }
            Err(err) => {
                if err.code() == ERROR_ACCESS_DENIED.into() {
                    KillResult::err(
                        pid,
                        "access_denied",
                        "权限不足。请以管理员身份重新打开后再试",
                    )
                } else {
                    KillResult::err(pid, "not_found", format!("进程 PID {pid} 不存在或无法打开"))
                }
            }
        }
    }
}

fn snapshot_processes() -> HashMap<u32, ProcInfo> {
    let mut map = HashMap::new();
    unsafe {
        let snap = match CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
            Ok(h) => h,
            Err(_) => return map,
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snap, &mut entry).is_ok() {
            loop {
                let name = wchar_z(&entry.szExeFile);
                let path = query_image_path(entry.th32ProcessID);
                map.insert(
                    entry.th32ProcessID,
                    ProcInfo {
                        name,
                        path,
                    },
                );
                if Process32NextW(snap, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }
    map
}

fn query_image_path(pid: u32) -> Option<String> {
    let handle = open_query_handle(pid)?;
    let path = image_path_from_handle(handle);
    unsafe {
        let _ = CloseHandle(handle);
    }
    path
}

pub fn enrich_process_detail(detail: &mut ProcessDetail) {
    enable_debug_privilege();

    if let Some(handle) = open_query_handle(detail.pid) {
        if blank(&detail.exe_path) {
            if let Some(path) = image_path_from_handle(handle) {
                detail.exe_path = Some(path);
            }
        }
        if blank(&detail.command_line) {
            if let Some(cmd) = command_line_from_handle(handle) {
                detail.command_line = Some(cmd);
            }
        }
        if blank(&detail.command_line) || blank(&detail.exe_path) || blank(&detail.working_dir) {
            fill_from_peb(handle, detail);
        }
        if detail.started_at.is_none() {
            if let Some(started) = start_time_from_handle(handle) {
                detail.started_at = Some(started);
            }
        }
        unsafe {
            let _ = CloseHandle(handle);
        }
    }

    if blank(&detail.command_line) || blank(&detail.exe_path) {
        fill_from_service(detail.pid, detail);
    }
    if blank(&detail.command_line) || blank(&detail.exe_path) {
        fill_from_wmi(detail.pid, detail);
    }
    if detail.parent_pid.is_none() {
        detail.parent_pid = parent_pid(detail.pid);
    }
}

fn blank(s: &Option<String>) -> bool {
    s.as_ref().map(|x| x.trim().is_empty()).unwrap_or(true)
}

fn open_query_handle(pid: u32) -> Option<HANDLE> {
    if pid <= 4 {
        return None;
    }
    enable_debug_privilege();
    let rights = [
        PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ,
        PROCESS_QUERY_INFORMATION | PROCESS_VM_READ,
        PROCESS_QUERY_LIMITED_INFORMATION,
        PROCESS_QUERY_INFORMATION,
    ];
    for right in rights {
        if let Ok(handle) = unsafe { OpenProcess(right, false, pid) } {
            return Some(handle);
        }
    }
    None
}

fn image_path_from_handle(handle: HANDLE) -> Option<String> {
    unsafe {
        let mut buf = [0u16; 1024];
        for flag in [PROCESS_NAME_WIN32, PROCESS_NAME_NATIVE] {
            let mut len = buf.len() as u32;
            if QueryFullProcessImageNameW(handle, flag, PWSTR(buf.as_mut_ptr()), &mut len).is_ok()
                && len > 0
            {
                let raw = String::from_utf16_lossy(&buf[..len as usize]);
                if flag == PROCESS_NAME_NATIVE {
                    return Some(native_to_win32(&raw).unwrap_or(raw));
                }
                return Some(raw);
            }
        }
        let n = K32GetModuleFileNameExW(handle, None, &mut buf);
        if n > 0 {
            return Some(String::from_utf16_lossy(&buf[..n as usize]));
        }
        let n = K32GetProcessImageFileNameW(handle, &mut buf);
        if n > 0 {
            let raw = String::from_utf16_lossy(&buf[..n as usize]);
            return Some(native_to_win32(&raw).unwrap_or(raw));
        }
        None
    }
}

fn native_to_win32(nt_path: &str) -> Option<String> {
    let nt_path = nt_path.trim();
    if !nt_path.starts_with('\\') {
        return None;
    }
    for letter in b'A'..=b'Z' {
        let drive = format!("{}:", letter as char);
        let mut drive_w: Vec<u16> = drive.encode_utf16().chain(std::iter::once(0)).collect();
        let mut device = [0u16; 512];
        let n = unsafe { QueryDosDeviceW(PCWSTR(drive_w.as_mut_ptr()), Some(&mut device)) };
        if n == 0 {
            continue;
        }
        let device_s = wchar_z(&device);
        if !device_s.is_empty() && nt_path.starts_with(&device_s) {
            return Some(format!("{drive}{}", &nt_path[device_s.len()..]));
        }
    }
    None
}

fn command_line_from_handle(handle: HANDLE) -> Option<String> {
    unsafe {
        let mut needed = 0u32;
        let _ = NtQueryInformationProcess(
            handle,
            PROCESS_COMMAND_LINE_INFORMATION,
            std::ptr::null_mut(),
            0,
            &mut needed,
        );
        let mut size = needed.max(16);
        for _ in 0..4 {
            let mut words = vec![0u64; (size as usize).div_ceil(8)];
            let status = NtQueryInformationProcess(
                handle,
                PROCESS_COMMAND_LINE_INFORMATION,
                words.as_mut_ptr() as *mut c_void,
                (words.len() * 8) as u32,
                &mut needed,
            );
            if status == -1073741820i32 && needed > size {
                size = needed;
                continue;
            }
            if status < 0 {
                return None;
            }
            let bytes = std::slice::from_raw_parts(words.as_ptr() as *const u8, words.len() * 8);
            return unicode_from_query_buffer(bytes);
        }
        None
    }
}

fn unicode_from_query_buffer(buf: &[u8]) -> Option<String> {
    if buf.len() < 16 {
        return None;
    }
    let length = u16::from_le_bytes([buf[0], buf[1]]) as usize;
    if length == 0 || length % 2 != 0 {
        return None;
    }
    let ptr = usize::from_le_bytes(buf[8..16].try_into().ok()?);
    let start = buf.as_ptr() as usize;
    let end = start + buf.len();
    let slice = if ptr >= start && ptr.checked_add(length).is_some_and(|p| p <= end) {
        &buf[ptr - start..ptr - start + length]
    } else if 16 + length <= buf.len() {
        &buf[16..16 + length]
    } else {
        return None;
    };
    let chars: Vec<u16> = slice
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    let text = String::from_utf16_lossy(&chars).trim().to_string();
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

fn fill_from_peb(handle: HANDLE, detail: &mut ProcessDetail) {
    let mut wow = windows::Win32::Foundation::BOOL(0);
    let is_wow = unsafe { IsWow64Process(handle, &mut wow).is_ok() && wow.as_bool() };
    if is_wow {
        fill_from_peb32(handle, detail);
        return;
    }
    let Some(peb) = peb_address(handle) else {
        return;
    };
    let Some(params) = read_usize(handle, peb + 0x20) else {
        return;
    };
    if params == 0 {
        return;
    }
    if blank(&detail.exe_path) {
        if let Some(path) = read_remote_unicode(handle, params + 0x60, 16) {
            detail.exe_path = Some(path);
        }
    }
    if blank(&detail.command_line) {
        if let Some(cmd) = read_remote_unicode(handle, params + 0x70, 16) {
            detail.command_line = Some(cmd);
        }
    }
    if blank(&detail.working_dir) {
        if let Some(cwd) = read_remote_unicode(handle, params + 0x38, 16) {
            detail.working_dir = Some(cwd);
        }
    }
}

fn fill_from_peb32(handle: HANDLE, detail: &mut ProcessDetail) {
    let Some(peb) = wow64_peb(handle) else {
        return;
    };
    let Some(params) = read_u32(handle, peb + 0x10) else {
        return;
    };
    if params == 0 {
        return;
    }
    let params = params as usize;
    if blank(&detail.exe_path) {
        if let Some(path) = read_remote_unicode(handle, params + 0x38, 8) {
            detail.exe_path = Some(path);
        }
    }
    if blank(&detail.command_line) {
        if let Some(cmd) = read_remote_unicode(handle, params + 0x40, 8) {
            detail.command_line = Some(cmd);
        }
    }
    if blank(&detail.working_dir) {
        if let Some(cwd) = read_remote_unicode(handle, params + 0x24, 8) {
            detail.working_dir = Some(cwd);
        }
    }
}

fn peb_address(handle: HANDLE) -> Option<usize> {
    let mut pbi = [0usize; 6];
    let mut needed = 0u32;
    let status = unsafe {
        NtQueryInformationProcess(
            handle,
            PROCESS_BASIC_INFORMATION,
            pbi.as_mut_ptr() as *mut c_void,
            (pbi.len() * size_of::<usize>()) as u32,
            &mut needed,
        )
    };
    if status < 0 {
        return None;
    }
    let peb = pbi[1];
    if peb == 0 {
        None
    } else {
        Some(peb)
    }
}

fn wow64_peb(handle: HANDLE) -> Option<usize> {
    let mut peb32 = 0usize;
    let mut needed = 0u32;
    let status = unsafe {
        NtQueryInformationProcess(
            handle,
            PROCESS_WOW64_INFORMATION,
            &mut peb32 as *mut usize as *mut c_void,
            size_of::<usize>() as u32,
            &mut needed,
        )
    };
    if status < 0 || peb32 == 0 {
        None
    } else {
        Some(peb32)
    }
}

fn read_mem(handle: HANDLE, addr: usize, len: usize) -> Option<Vec<u8>> {
    if addr == 0 || len == 0 || len > 64 * 1024 {
        return None;
    }
    let mut buf = vec![0u8; len];
    let mut got = 0usize;
    unsafe {
        ReadProcessMemory(
            handle,
            addr as *const c_void,
            buf.as_mut_ptr() as *mut c_void,
            len,
            Some(&mut got),
        )
        .ok()?;
    }
    if got == 0 {
        return None;
    }
    buf.truncate(got);
    Some(buf)
}

fn read_usize(handle: HANDLE, addr: usize) -> Option<usize> {
    let buf = read_mem(handle, addr, size_of::<usize>())?;
    if buf.len() < size_of::<usize>() {
        return None;
    }
    Some(usize::from_le_bytes(buf[..size_of::<usize>()].try_into().ok()?))
}

fn read_u32(handle: HANDLE, addr: usize) -> Option<u32> {
    let buf = read_mem(handle, addr, 4)?;
    if buf.len() < 4 {
        return None;
    }
    Some(u32::from_le_bytes(buf[..4].try_into().ok()?))
}

fn read_remote_unicode(handle: HANDLE, us_addr: usize, us_size: usize) -> Option<String> {
    let raw = read_mem(handle, us_addr, us_size)?;
    if raw.len() < 8 {
        return None;
    }
    let length = u16::from_le_bytes([raw[0], raw[1]]) as usize;
    if length == 0 || length % 2 != 0 || length > 32 * 1024 {
        return None;
    }
    let ptr = if us_size >= 16 && raw.len() >= 16 {
        usize::from_le_bytes(raw[8..16].try_into().ok()?)
    } else {
        u32::from_le_bytes(raw[4..8].try_into().ok()?) as usize
    };
    let bytes = read_mem(handle, ptr, length)?;
    let chars: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    let text = String::from_utf16_lossy(&chars).trim().to_string();
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

fn fill_from_service(pid: u32, detail: &mut ProcessDetail) {
    let Some(bin) = service_binary_for_pid(pid) else {
        return;
    };
    if blank(&detail.command_line) {
        detail.command_line = Some(bin.clone());
    }
    if blank(&detail.exe_path) {
        detail.exe_path = exe_from_command(&bin);
    }
}

fn service_binary_for_pid(pid: u32) -> Option<String> {
    unsafe {
        let scm = OpenSCManagerW(
            None,
            None,
            SC_MANAGER_CONNECT | SC_MANAGER_ENUMERATE_SERVICE,
        )
        .ok()?;
        let mut needed = 0u32;
        let mut returned = 0u32;
        let _ = EnumServicesStatusExW(
            scm,
            SC_ENUM_PROCESS_INFO,
            SERVICE_WIN32,
            SERVICE_STATE_ALL,
            None,
            &mut needed,
            &mut returned,
            None,
            None,
        );
        if needed == 0 {
            let _ = CloseServiceHandle(scm);
            return None;
        }
        let mut buf = vec![0u8; needed as usize];
        if EnumServicesStatusExW(
            scm,
            SC_ENUM_PROCESS_INFO,
            SERVICE_WIN32,
            SERVICE_STATE_ALL,
            Some(&mut buf),
            &mut needed,
            &mut returned,
            None,
            None,
        )
        .is_err()
        {
            let _ = CloseServiceHandle(scm);
            return None;
        }
        let n = returned as usize;
        let rows = std::slice::from_raw_parts(buf.as_ptr() as *const ENUM_SERVICE_STATUS_PROCESSW, n);
        let mut found = None;
        for row in rows {
            if row.ServiceStatusProcess.dwProcessId == pid {
                found = Some(row.lpServiceName);
                break;
            }
        }
        let Some(name) = found else {
            let _ = CloseServiceHandle(scm);
            return None;
        };
        let svc = match OpenServiceW(scm, PCWSTR(name.0), SERVICE_QUERY_CONFIG) {
            Ok(h) => h,
            Err(_) => {
                let _ = CloseServiceHandle(scm);
                return None;
            }
        };
        let mut cfg_needed = 0u32;
        let _ = QueryServiceConfigW(svc, None, 0, &mut cfg_needed);
        let mut cfg_buf = vec![0u8; cfg_needed.max(8) as usize];
        let ok = QueryServiceConfigW(
            svc,
            Some(cfg_buf.as_mut_ptr() as *mut _),
            cfg_buf.len() as u32,
            &mut cfg_needed,
        )
        .is_ok();
        let path = if ok {
            let cfg = &*(cfg_buf.as_ptr() as *const windows::Win32::System::Services::QUERY_SERVICE_CONFIGW);
            let p = cfg.lpBinaryPathName;
            if p.is_null() {
                None
            } else {
                Some(p.to_string().unwrap_or_default())
            }
        } else {
            None
        };
        let _ = CloseServiceHandle(svc);
        let _ = CloseServiceHandle(scm);
        path.filter(|s| !s.trim().is_empty())
    }
}

fn exe_from_command(cmd: &str) -> Option<String> {
    let cmd = cmd.trim();
    if cmd.is_empty() {
        return None;
    }
    if cmd.starts_with('"') {
        return cmd.split('"').nth(1).map(|s| s.to_string());
    }
    cmd.split_whitespace().next().map(|s| s.to_string())
}

fn fill_from_wmi(pid: u32, detail: &mut ProcessDetail) {
    let Some((exe, cmd)) = wmi_process(pid) else {
        return;
    };
    if blank(&detail.exe_path) {
        if let Some(path) = exe {
            detail.exe_path = Some(path);
        }
    }
    if blank(&detail.command_line) {
        if let Some(line) = cmd {
            detail.command_line = Some(line);
        }
    }
}

fn wmi_process(pid: u32) -> Option<(Option<String>, Option<String>)> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let locator: IWbemLocator =
            CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER).ok()?;
        let services = locator
            .ConnectServer(
                &BSTR::from("ROOT\\CIMV2"),
                &BSTR::new(),
                &BSTR::new(),
                &BSTR::new(),
                0,
                &BSTR::new(),
                None,
            )
            .ok()?;
        let _ = CoSetProxyBlanket(
            &services,
            RPC_C_AUTHN_WINNT,
            RPC_C_AUTHZ_NONE,
            None,
            RPC_C_AUTHN_LEVEL_CALL,
            RPC_C_IMP_LEVEL_IMPERSONATE,
            None,
            EOAC_NONE,
        );
        let enumerator = services
            .ExecQuery(
                &BSTR::from("WQL"),
                &BSTR::from(format!(
                    "SELECT CommandLine, ExecutablePath FROM Win32_Process WHERE ProcessId = {pid}"
                )),
                WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
                None,
            )
            .ok()?;
        let mut row: [Option<IWbemClassObject>; 1] = [None];
        let mut returned = 0u32;
        let hr = enumerator.Next(WBEM_INFINITE, &mut row, &mut returned);
        if hr.is_err() || returned == 0 {
            return None;
        }
        let obj = row[0].as_ref()?;
        Some((wmi_string(obj, "ExecutablePath"), wmi_string(obj, "CommandLine")))
    }
}

fn wmi_string(obj: &IWbemClassObject, name: &str) -> Option<String> {
    unsafe {
        let mut value = VARIANT::default();
        let mut wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
        obj.Get(PCWSTR(wide.as_mut_ptr()), 0, &mut value, None, None).ok()?;
        let s = BSTR::try_from(&value).ok()?.to_string();
        if s.is_empty() {
            None
        } else {
            Some(s)
        }
    }
}

fn start_time_from_handle(handle: HANDLE) -> Option<i64> {
    unsafe {
        let mut created = FILETIME::default();
        let mut exit = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        GetProcessTimes(handle, &mut created, &mut exit, &mut kernel, &mut user).ok()?;
        let ticks =
            ((created.dwHighDateTime as u64) << 32) | created.dwLowDateTime as u64;
        if ticks == 0 {
            return None;
        }
        Some((ticks / 10_000_000) as i64 - 11_644_473_600)
    }
}

fn parent_pid(pid: u32) -> Option<u32> {
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut found = None;
        if Process32FirstW(snap, &mut entry).is_ok() {
            loop {
                if entry.th32ProcessID == pid {
                    found = Some(entry.th32ParentProcessID);
                    break;
                }
                if Process32NextW(snap, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
        found.filter(|p| *p > 0)
    }
}

fn enable_debug_privilege() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
            &mut token,
        )
        .is_err()
        {
            return;
        }
        let mut luid = windows::Win32::Foundation::LUID::default();
        let name: Vec<u16> = "SeDebugPrivilege\0".encode_utf16().collect();
        if LookupPrivilegeValueW(PCWSTR::null(), PCWSTR(name.as_ptr()), &mut luid).is_err() {
            let _ = CloseHandle(token);
            return;
        }
        let privileges = TOKEN_PRIVILEGES {
            PrivilegeCount: 1,
            Privileges: [LUID_AND_ATTRIBUTES {
                Luid: luid,
                Attributes: SE_PRIVILEGE_ENABLED,
            }],
        };
        let _ = AdjustTokenPrivileges(token, false, Some(&privileges), 0, None, None);
        let _ = CloseHandle(token);
    });
}

fn collect_tcp4(procs: &HashMap<u32, ProcInfo>, out: &mut Vec<PortRecord>) -> Result<(), String> {
    let buf = tcp_table(AF_INET.0 as u32)?;
    if buf.is_empty() {
        return Ok(());
    }
    unsafe {
        let table = &*(buf.as_ptr() as *const MIB_TCPTABLE_OWNER_PID);
        let n = table.dwNumEntries as usize;
        let rows = std::slice::from_raw_parts(table.table.as_ptr(), n);
        for row in rows {
            push_tcp4(row, procs, out);
        }
    }
    Ok(())
}

fn collect_tcp6(procs: &HashMap<u32, ProcInfo>, out: &mut Vec<PortRecord>) -> Result<(), String> {
    let buf = tcp_table(AF_INET6.0 as u32)?;
    if buf.is_empty() {
        return Ok(());
    }
    unsafe {
        let table = &*(buf.as_ptr() as *const MIB_TCP6TABLE_OWNER_PID);
        let n = table.dwNumEntries as usize;
        let rows = std::slice::from_raw_parts(table.table.as_ptr(), n);
        for row in rows {
            push_tcp6(row, procs, out);
        }
    }
    Ok(())
}

fn collect_udp4(procs: &HashMap<u32, ProcInfo>, out: &mut Vec<PortRecord>) -> Result<(), String> {
    let buf = udp_table(AF_INET.0 as u32)?;
    if buf.is_empty() {
        return Ok(());
    }
    unsafe {
        let table = &*(buf.as_ptr() as *const MIB_UDPTABLE_OWNER_PID);
        let n = table.dwNumEntries as usize;
        let rows = std::slice::from_raw_parts(table.table.as_ptr(), n);
        for row in rows {
            push_udp4(row, procs, out);
        }
    }
    Ok(())
}

fn collect_udp6(procs: &HashMap<u32, ProcInfo>, out: &mut Vec<PortRecord>) -> Result<(), String> {
    let buf = udp_table(AF_INET6.0 as u32)?;
    if buf.is_empty() {
        return Ok(());
    }
    unsafe {
        let table = &*(buf.as_ptr() as *const MIB_UDP6TABLE_OWNER_PID);
        let n = table.dwNumEntries as usize;
        let rows = std::slice::from_raw_parts(table.table.as_ptr(), n);
        for row in rows {
            push_udp6(row, procs, out);
        }
    }
    Ok(())
}

fn push_tcp4(row: &MIB_TCPROW_OWNER_PID, procs: &HashMap<u32, ProcInfo>, out: &mut Vec<PortRecord>) {
    let local_port = net_port(row.dwLocalPort);
    let remote_port = net_port(row.dwRemotePort);
    let local_addr = ipv4(row.dwLocalAddr);
    let remote_addr = ipv4(row.dwRemoteAddr);
    let state = tcp_state(row.dwState);
    let remote = if state == "listen" || (row.dwRemoteAddr == 0 && remote_port == 0) {
        None
    } else {
        Some(remote_addr)
    };
    let remote_port = remote.as_ref().map(|_| remote_port);
    out.push(record(
        "tcp",
        local_addr,
        local_port,
        remote,
        remote_port,
        state,
        row.dwOwningPid,
        procs,
    ));
}

fn push_tcp6(row: &MIB_TCP6ROW_OWNER_PID, procs: &HashMap<u32, ProcInfo>, out: &mut Vec<PortRecord>) {
    let local_port = net_port(row.dwLocalPort);
    let remote_port = net_port(row.dwRemotePort);
    let local_addr = ipv6(&row.ucLocalAddr);
    let remote_addr = ipv6(&row.ucRemoteAddr);
    let state = tcp_state(row.dwState);
    let remote_is_unspec = row.ucRemoteAddr.iter().all(|b| *b == 0) && remote_port == 0;
    let remote = if state == "listen" || remote_is_unspec {
        None
    } else {
        Some(remote_addr)
    };
    let remote_port = remote.as_ref().map(|_| remote_port);
    out.push(record(
        "tcp",
        local_addr,
        local_port,
        remote,
        remote_port,
        state,
        row.dwOwningPid,
        procs,
    ));
}

fn push_udp4(row: &MIB_UDPROW_OWNER_PID, procs: &HashMap<u32, ProcInfo>, out: &mut Vec<PortRecord>) {
    out.push(record(
        "udp",
        ipv4(row.dwLocalAddr),
        net_port(row.dwLocalPort),
        None,
        None,
        "listen",
        row.dwOwningPid,
        procs,
    ));
}

fn push_udp6(row: &MIB_UDP6ROW_OWNER_PID, procs: &HashMap<u32, ProcInfo>, out: &mut Vec<PortRecord>) {
    out.push(record(
        "udp",
        ipv6(&row.ucLocalAddr),
        net_port(row.dwLocalPort),
        None,
        None,
        "listen",
        row.dwOwningPid,
        procs,
    ));
}

fn record(
    protocol: &str,
    local_addr: String,
    local_port: u16,
    remote_addr: Option<String>,
    remote_port: Option<u16>,
    state: &str,
    pid: u32,
    procs: &HashMap<u32, ProcInfo>,
) -> PortRecord {
    let (process_name, process_path) = match procs.get(&pid) {
        Some(p) => (p.name.clone(), p.path.clone()),
        None if pid == 0 => ("—".into(), None),
        None => (format!("PID {pid}"), None),
    };
    let risk = risk::classify(pid, &process_name, local_port).to_string();
    let remote_key = match (&remote_addr, remote_port) {
        (Some(a), Some(p)) => format!("{a}:{p}"),
        _ => String::new(),
    };
    PortRecord {
        id: format!("{protocol}|{local_addr}|{local_port}|{remote_key}|{state}|{pid}"),
        protocol: protocol.into(),
        local_addr,
        local_port,
        remote_addr,
        remote_port,
        state: state.into(),
        pid,
        process_name,
        process_path,
        risk,
    }
}

fn tcp_table(af: u32) -> Result<Vec<u8>, String> {
    sized_table(|ptr, size| unsafe {
        GetExtendedTcpTable(ptr, size, true, af, TCP_TABLE_OWNER_PID_ALL, 0)
    })
}

fn udp_table(af: u32) -> Result<Vec<u8>, String> {
    sized_table(|ptr, size| unsafe {
        GetExtendedUdpTable(ptr, size, true, af, UDP_TABLE_OWNER_PID, 0)
    })
}

fn sized_table(
    mut call: impl FnMut(Option<*mut core::ffi::c_void>, *mut u32) -> u32,
) -> Result<Vec<u8>, String> {
    let mut size = 0u32;
    let first = call(None, &mut size);
    if size == 0 {
        return Err(format!("查询连接表失败，错误码 {first}"));
    }
    let mut words = vec![0u64; (size as usize).div_ceil(8)];
    let err = call(Some(words.as_mut_ptr() as *mut core::ffi::c_void), &mut size);
    if err != 0 {
        return Err(format!("查询连接表失败，错误码 {err}"));
    }
    let bytes = size as usize;
    let mut buf = vec![0u8; bytes];
    buf.copy_from_slice(unsafe {
        std::slice::from_raw_parts(words.as_ptr() as *const u8, bytes)
    });
    Ok(buf)
}

fn net_port(p: u32) -> u16 {
    u16::from_be((p & 0xFFFF) as u16)
}

fn ipv4(addr: u32) -> String {
    Ipv4Addr::from(addr.to_ne_bytes()).to_string()
}

fn ipv6(bytes: &[u8; 16]) -> String {
    Ipv6Addr::from(*bytes).to_string()
}

fn tcp_state(state: u32) -> &'static str {
    match state {
        2 => "listen",
        3 => "syn_sent",
        5 => "established",
        8 => "close_wait",
        11 => "time_wait",
        _ => "other",
    }
}

fn wchar_z(buf: &[u16]) -> String {
    let len = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

pub fn is_elevated() -> bool {
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut elev = TOKEN_ELEVATION::default();
        let mut len = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            Some((&mut elev as *mut TOKEN_ELEVATION).cast()),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(token);
        ok && elev.TokenIsElevated != 0
    }
}

pub fn relaunch_elevated() -> Result<(), String> {
    if is_elevated() {
        return Ok(());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let cwd = std::env::current_dir().unwrap_or_else(|_| exe.parent().unwrap_or(std::path::Path::new(".")).to_path_buf());
    let params = std::env::args().skip(1).collect::<Vec<_>>().join(" ");
    let exe_w: Vec<u16> = exe.to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect();
    let cwd_w: Vec<u16> = cwd.to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect();
    let params_w: Vec<u16> = params.encode_utf16().chain(std::iter::once(0)).collect();
    let ret = unsafe {
        ShellExecuteW(
            None,
            windows::core::w!("runas"),
            PCWSTR(exe_w.as_ptr()),
            if params.is_empty() {
                PCWSTR::null()
            } else {
                PCWSTR(params_w.as_ptr())
            },
            PCWSTR(cwd_w.as_ptr()),
            SW_SHOWNORMAL,
        )
    };
    if ret.0 as isize <= 32 {
        return Err("已取消或无法获取管理员权限".into());
    }
    std::process::exit(0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_local_ports() {
        let rows = list_ports().expect("list_ports");
        assert!(
            rows.iter().any(|r| r.local_port > 0),
            "expected at least one socket with a local port"
        );
    }
}
