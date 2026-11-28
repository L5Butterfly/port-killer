import { invoke as tauriInvoke } from "@tauri-apps/api/core";

export function isDesktopShell(): boolean {
  return (
    typeof window !== "undefined" &&
    "__TAURI_INTERNALS__" in window &&
    typeof (window as Window & { __TAURI_INTERNALS__?: { invoke?: unknown } })
      .__TAURI_INTERNALS__?.invoke === "function"
  );
}

export async function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!isDesktopShell()) {
    throw new Error(
      "当前是浏览器页面，读不到本机端口。请运行 npm run tauri dev，在弹出的「端口终结者」窗口里调试。",
    );
  }
  return tauriInvoke<T>(cmd, args);
}
