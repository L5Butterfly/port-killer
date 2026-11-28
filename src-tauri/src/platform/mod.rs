#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{enrich_process_detail, is_elevated, kill_process, list_ports, relaunch_elevated};

#[cfg(not(windows))]
mod unix;
#[cfg(not(windows))]
pub use unix::{kill_process, list_ports};
#[cfg(not(windows))]
use crate::model::ProcessDetail;

#[cfg(not(windows))]
pub fn enrich_process_detail(detail: &mut ProcessDetail) {
    #[cfg(target_os = "linux")]
    {
        use std::fs;
        if blank(&detail.command_line) {
            if let Ok(bytes) = fs::read(format!("/proc/{}/cmdline", detail.pid)) {
                let cmd = bytes
                    .split(|b| *b == 0)
                    .filter(|p| !p.is_empty())
                    .map(|p| String::from_utf8_lossy(p).into_owned())
                    .collect::<Vec<_>>()
                    .join(" ");
                if !cmd.trim().is_empty() {
                    detail.command_line = Some(cmd);
                }
            }
        }
        if blank(&detail.exe_path) {
            if let Ok(p) = fs::read_link(format!("/proc/{}/exe", detail.pid)) {
                detail.exe_path = Some(p.to_string_lossy().into_owned());
            }
        }
        if blank(&detail.working_dir) {
            if let Ok(p) = fs::read_link(format!("/proc/{}/cwd", detail.pid)) {
                detail.working_dir = Some(p.to_string_lossy().into_owned());
            }
        }
    }
}

#[cfg(not(windows))]
fn blank(s: &Option<String>) -> bool {
    s.as_ref().map(|x| x.trim().is_empty()).unwrap_or(true)
}

#[cfg(not(windows))]
pub fn is_elevated() -> bool {
    #[cfg(unix)]
    unsafe {
        libc::geteuid() == 0
    }
    #[cfg(not(unix))]
    {
        false
    }
}

#[cfg(not(windows))]
pub fn relaunch_elevated() -> Result<(), String> {
    Err("请使用 sudo 启动本程序以读取受保护进程信息".into())
}
