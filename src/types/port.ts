export type Protocol = "tcp" | "udp";
export type SocketState =
  | "listen"
  | "established"
  | "time_wait"
  | "close_wait"
  | "syn_sent"
  | "other";
export type Risk = "normal" | "warn" | "system";

export interface PortRecord {
  id: string;
  protocol: Protocol;
  localAddr: string;
  localPort: number;
  remoteAddr: string | null;
  remotePort: number | null;
  state: SocketState;
  pid: number;
  processName: string;
  processPath: string | null;
  risk: Risk;
}

export interface ProcessDetail {
  pid: number;
  name: string;
  exePath: string | null;
  commandLine: string | null;
  workingDir: string | null;
  parentPid: number | null;
  user: string | null;
  startedAt: number | null;
  memoryBytes: number | null;
}

export interface KillResult {
  ok: boolean;
  pid: number;
  code: "killed" | "not_found" | "access_denied" | "protected" | "busy" | string;
  message: string;
}

export interface LogItem {
  t: string;
  ok: boolean;
  text: string;
}

export const STATE_LABEL: Record<string, string> = {
  listen: "LISTEN",
  established: "ESTABLISHED",
  time_wait: "TIME_WAIT",
  close_wait: "CLOSE_WAIT",
  syn_sent: "SYN_SENT",
  other: "OTHER",
};

export const RISK_LABEL: Record<Risk, string> = {
  normal: "普通",
  warn: "需确认",
  system: "系统保护",
};
