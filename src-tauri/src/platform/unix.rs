use crate::model::{KillRequest, KillResult, PortRecord};
use crate::risk;

#[cfg(target_os = "linux")]
use std::collections::HashMap;
#[cfg(target_os = "linux")]
use std::fs;
#[cfg(target_os = "linux")]
use std::net::{Ipv4Addr, Ipv6Addr};
#[cfg(target_os = "linux")]
use std::path::Path;

#[cfg(target_os = "linux")]
struct ProcInfo {
    name: String,
    path: Option<String>,
}

pub fn list_ports() -> Result<Vec<PortRecord>, String> {
    #[cfg(not(target_os = "linux"))]
    {
        return Err("当前仅支持 Windows 与 Linux".into());
    }
    #[cfg(target_os = "linux")]
    {
        let inodes = inode_owners();
        let procs = process_map();
        let mut rows = Vec::new();
        parse_proc_table("/proc/net/tcp", "tcp", false, &inodes, &procs, &mut rows)?;
        parse_proc_table("/proc/net/tcp6", "tcp", true, &inodes, &procs, &mut rows)?;
        parse_proc_table("/proc/net/udp", "udp", false, &inodes, &procs, &mut rows)?;
        parse_proc_table("/proc/net/udp6", "udp", true, &inodes, &procs, &mut rows)?;
        for (i, row) in rows.iter_mut().enumerate() {
            row.id = format!("{}#{i}", row.id);
        }
        Ok(rows)
    }
}

pub fn kill_process(req: KillRequest) -> KillResult {
    #[cfg(not(target_os = "linux"))]
    {
        return KillResult::err(req.pid, "busy", "当前仅支持 Windows 与 Linux");
    }
    #[cfg(target_os = "linux")]
    {
        let pid = req.pid;
        if pid == 0 {
            return KillResult::err(pid, "not_found", "该条目没有可结束的进程");
        }
        let name = process_name(pid);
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
        let rc = unsafe { libc::kill(pid as libc::pid_t, libc::SIGKILL) };
        if rc == 0 {
            KillResult {
                ok: true,
                pid,
                code: "killed".into(),
                message: format!("已结束进程 PID {pid}{port_hint}"),
            }
        } else {
            match std::io::Error::last_os_error().raw_os_error() {
                Some(libc::EPERM) | Some(libc::EACCES) => KillResult::err(
                    pid,
                    "access_denied",
                    "权限不足。请用 sudo 或对应用户权限再试",
                ),
                Some(libc::ESRCH) => {
                    KillResult::err(pid, "not_found", format!("进程 PID {pid} 不存在"))
                }
                _ => KillResult::err(pid, "busy", format!("结束 PID {pid} 失败")),
            }
        }
    }
}

#[cfg(target_os = "linux")]
fn inode_owners() -> HashMap<u64, u32> {
    let mut map = HashMap::new();
    let Ok(proc_dir) = fs::read_dir("/proc") else {
        return map;
    };
    for entry in proc_dir.flatten() {
        let name = entry.file_name();
        let Some(pid) = name.to_str().and_then(|s| s.parse::<u32>().ok()) else {
            continue;
        };
        let fd_dir = entry.path().join("fd");
        let Ok(fds) = fs::read_dir(fd_dir) else {
            continue;
        };
        for fd in fds.flatten() {
            let Ok(link) = fs::read_link(fd.path()) else {
                continue;
            };
            let Some(s) = link.to_str() else { continue };
            let Some(inner) = s.strip_prefix("socket:[") else {
                continue;
            };
            let Some(num) = inner.strip_suffix(']') else {
                continue;
            };
            if let Ok(inode) = num.parse::<u64>() {
                map.entry(inode).or_insert(pid);
            }
        }
    }
    map
}

#[cfg(target_os = "linux")]
fn process_map() -> HashMap<u32, ProcInfo> {
    let mut map = HashMap::new();
    let Ok(proc_dir) = fs::read_dir("/proc") else {
        return map;
    };
    for entry in proc_dir.flatten() {
        let Some(pid) = entry
            .file_name()
            .to_str()
            .and_then(|s| s.parse::<u32>().ok())
        else {
            continue;
        };
        map.insert(
            pid,
            ProcInfo {
                name: process_name(pid),
                path: process_path(pid),
            },
        );
    }
    map
}

#[cfg(target_os = "linux")]
fn process_name(pid: u32) -> String {
    fs::read_to_string(format!("/proc/{pid}/comm"))
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| format!("PID {pid}"))
}

#[cfg(target_os = "linux")]
fn process_path(pid: u32) -> Option<String> {
    fs::read_link(format!("/proc/{pid}/exe"))
        .ok()
        .map(|p| p.to_string_lossy().into_owned())
}

#[cfg(target_os = "linux")]
fn parse_proc_table(
    path: &str,
    protocol: &str,
    ipv6: bool,
    inodes: &HashMap<u64, u32>,
    procs: &HashMap<u32, ProcInfo>,
    out: &mut Vec<PortRecord>,
) -> Result<(), String> {
    if !Path::new(path).exists() {
        return Ok(());
    }
    let text = fs::read_to_string(path).map_err(|e| format!("读取 {path} 失败: {e}"))?;
    for (i, line) in text.lines().enumerate() {
        if i == 0 {
            continue;
        }
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() < 10 {
            continue;
        }
        let (local_addr, local_port) = parse_endpoint(cols[1], ipv6)?;
        let (remote_addr, remote_port) = parse_endpoint(cols[2], ipv6)?;
        let inode: u64 = cols[9].parse().unwrap_or(0);
        let pid = inodes.get(&inode).copied().unwrap_or(0);
        let state = if protocol == "udp" {
            "listen"
        } else {
            tcp_state(cols[3])
        };
        let remote = if state == "listen" || (is_unspec(&remote_addr) && remote_port == 0) {
            None
        } else {
            Some(remote_addr)
        };
        let remote_port = remote.as_ref().map(|_| remote_port);
        out.push(record(
            protocol,
            local_addr,
            local_port,
            remote,
            remote_port,
            state,
            pid,
            procs,
        ));
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn parse_endpoint(raw: &str, ipv6: bool) -> Result<(String, u16), String> {
    let (ip_hex, port_hex) = raw
        .split_once(':')
        .ok_or_else(|| format!("无效地址 {raw}"))?;
    let port = u16::from_str_radix(port_hex, 16).map_err(|_| format!("无效端口 {port_hex}"))?;
    let ip = if ipv6 {
        parse_ipv6_hex(ip_hex)?
    } else {
        parse_ipv4_hex(ip_hex)?
    };
    Ok((ip, port))
}

#[cfg(target_os = "linux")]
fn parse_ipv4_hex(s: &str) -> Result<String, String> {
    let n = u32::from_str_radix(s, 16).map_err(|_| format!("无效 IPv4 {s}"))?;
    Ok(Ipv4Addr::from(n.to_le_bytes()).to_string())
}

#[cfg(target_os = "linux")]
fn parse_ipv6_hex(s: &str) -> Result<String, String> {
    if s.len() != 32 {
        return Err(format!("无效 IPv6 {s}"));
    }
    let mut bytes = [0u8; 16];
    for i in 0..4 {
        let word = u32::from_str_radix(&s[i * 8..(i + 1) * 8], 16)
            .map_err(|_| format!("无效 IPv6 {s}"))?;
        bytes[i * 4..(i + 1) * 4].copy_from_slice(&word.to_le_bytes());
    }
    Ok(Ipv6Addr::from(bytes).to_string())
}

#[cfg(target_os = "linux")]
fn is_unspec(ip: &str) -> bool {
    ip == "0.0.0.0" || ip == "::"
}

#[cfg(target_os = "linux")]
fn tcp_state(hex: &str) -> &'static str {
    match u8::from_str_radix(hex, 16).unwrap_or(0) {
        0x0A => "listen",
        0x01 => "established",
        0x02 => "syn_sent",
        0x08 => "close_wait",
        0x06 => "time_wait",
        _ => "other",
    }
}

#[cfg(target_os = "linux")]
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
