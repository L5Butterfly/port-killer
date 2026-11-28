use crate::model::{KillRequest, KillResult, PortRecord, ProcessDetail};
use crate::platform;
use crate::process;
use std::collections::{HashMap, HashSet};

#[tauri::command]
pub fn list_ports(protocol: Option<String>) -> Result<Vec<PortRecord>, String> {
    let mut rows = collapse_rows(platform::list_ports()?);
    if let Some(filter) = protocol {
        let p = filter.to_ascii_lowercase();
        if p != "all" && !p.is_empty() {
            rows.retain(|r| r.protocol == p);
        }
    }
    rows.sort_by(|a, b| {
        state_rank(&a.state)
            .cmp(&state_rank(&b.state))
            .then(a.local_port.cmp(&b.local_port))
            .then(a.protocol.cmp(&b.protocol))
            .then(a.pid.cmp(&b.pid))
    });
    Ok(rows)
}

#[tauri::command]
pub fn resolve_port(port: u16) -> Result<Vec<PortRecord>, String> {
    let mut rows = collapse_rows(platform::list_ports()?);
    rows.retain(|r| r.local_port == port && r.pid > 0);
    rows.sort_by(|a, b| {
        a.pid
            .cmp(&b.pid)
            .then(state_rank(&a.state).cmp(&state_rank(&b.state)))
    });
    rows.dedup_by_key(|r| r.pid);
    Ok(rows)
}

#[tauri::command]
pub fn kill_process(pid: u32, ports: Vec<u16>, force: bool) -> KillResult {
    platform::kill_process(KillRequest { pid, ports, force })
}

#[tauri::command]
pub fn process_detail(pid: u32) -> Result<ProcessDetail, String> {
    process::process_detail(pid)
}

#[tauri::command]
pub fn is_elevated() -> bool {
    platform::is_elevated()
}

#[tauri::command]
pub fn relaunch_elevated() -> Result<(), String> {
    platform::relaunch_elevated()
}

#[tauri::command]
pub fn copy_text(text: String) -> Result<(), String> {
    arboard::Clipboard::new()
        .and_then(|mut c| c.set_text(text))
        .map_err(|e| e.to_string())
}

fn state_rank(state: &str) -> u8 {
    match state {
        "listen" => 0,
        "established" => 1,
        "syn_sent" => 2,
        "close_wait" => 3,
        "time_wait" => 4,
        _ => 5,
    }
}

/// Drop duplicate sockets and merge dual-stack LISTEN rows of the same pid/port/protocol.
fn collapse_rows(rows: Vec<PortRecord>) -> Vec<PortRecord> {
    let mut seen = HashSet::new();
    let mut listen: HashMap<(String, u16, u32), PortRecord> = HashMap::new();
    let mut others = Vec::new();

    for row in rows {
        let dup_key = (
            row.protocol.clone(),
            row.local_port,
            row.local_addr.clone(),
            row.remote_addr.clone(),
            row.remote_port,
            row.state.clone(),
            row.pid,
        );
        if !seen.insert(dup_key) {
            continue;
        }
        if row.state == "listen" {
            let key = (row.protocol.clone(), row.local_port, row.pid);
            listen
                .entry(key)
                .and_modify(|existing| {
                    if !existing
                        .local_addr
                        .split(", ")
                        .any(|addr| addr == row.local_addr)
                    {
                        existing.local_addr =
                            format!("{}, {}", existing.local_addr, row.local_addr);
                    }
                })
                .or_insert(row);
        } else {
            others.push(row);
        }
    }

    let mut out: Vec<PortRecord> = listen.into_values().chain(others).collect();
    for (i, row) in out.iter_mut().enumerate() {
        let base = row.id.split('#').next().unwrap_or(&row.id).to_string();
        row.id = format!("{base}#{i}");
    }
    out
}
