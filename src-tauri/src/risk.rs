const WARN_PORTS: &[u16] = &[
    22, 53, 80, 88, 135, 139, 443, 445, 1433, 3306, 3389, 5432, 27017,
];

const SYSTEM_NAMES: &[&str] = &[
    "system",
    "registry",
    "smss.exe",
    "csrss.exe",
    "wininit.exe",
    "services.exe",
    "lsass.exe",
    "svchost.exe",
    "lsm.exe",
    "winlogon.exe",
    "init",
    "systemd",
    "kthreadd",
    "systemd-resolved",
    "systemd-networkd",
    "networkmanager",
];

pub fn classify(pid: u32, process_name: &str, port: u16) -> &'static str {
    if is_hard_protected(pid, process_name) || is_system_name(process_name) {
        return "system";
    }
    if WARN_PORTS.contains(&port) {
        return "warn";
    }
    "normal"
}

pub fn is_hard_protected(pid: u32, process_name: &str) -> bool {
    if cfg!(windows) && pid <= 4 {
        return true;
    }
    if cfg!(unix) && pid <= 2 {
        return true;
    }
    let n = process_name.to_ascii_lowercase();
    matches!(
        n.as_str(),
        "system"
            | "registry"
            | "smss.exe"
            | "csrss.exe"
            | "wininit.exe"
            | "services.exe"
            | "lsass.exe"
            | "init"
            | "systemd"
            | "kthreadd"
    )
}

pub fn is_system_name(process_name: &str) -> bool {
    let n = process_name.to_ascii_lowercase();
    SYSTEM_NAMES.iter().any(|s| *s == n)
}
