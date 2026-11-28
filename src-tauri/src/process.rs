use crate::model::ProcessDetail;
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind, Users};

pub fn process_detail(pid: u32) -> Result<ProcessDetail, String> {
    if pid == 0 {
        return Err("该条目没有关联进程".into());
    }

    let mut sys = System::new();
    let handle = Pid::from_u32(pid);
    sys.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[handle]),
        true,
        ProcessRefreshKind::everything().with_user(UpdateKind::Always),
    );

    let proc = sys
        .process(handle)
        .ok_or_else(|| format!("找不到 PID {pid}，进程可能已退出"))?;

    let command_line = {
        let parts: Vec<String> = proc
            .cmd()
            .iter()
            .map(|s| s.to_string_lossy().into_owned())
            .collect();
        let joined = parts.join(" ");
        if joined.trim().is_empty() {
            None
        } else {
            Some(joined)
        }
    };

    let users = Users::new_with_refreshed_list();
    let user = proc
        .user_id()
        .and_then(|uid| users.get_user_by_id(uid).map(|u| u.name().to_string()));

    let started_at = {
        let t = proc.start_time();
        if t == 0 { None } else { Some(t as i64) }
    };

    let mut detail = ProcessDetail {
        pid,
        name: proc.name().to_string_lossy().into_owned(),
        exe_path: proc.exe().map(|p| p.to_string_lossy().into_owned()),
        command_line,
        working_dir: proc.cwd().map(|p| p.to_string_lossy().into_owned()),
        parent_pid: proc.parent().map(|p| p.as_u32()),
        user,
        started_at,
        memory_bytes: Some(proc.memory()),
    };
    crate::platform::enrich_process_detail(&mut detail);
    Ok(detail)
}
