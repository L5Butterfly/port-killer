import {
  Button,
  Callout,
  Card,
  CardBody,
  CardHeader,
  Code,
  Divider,
  Grid,
  H1,
  H2,
  H3,
  Pill,
  Row,
  Select,
  Spacer,
  Stack,
  Stat,
  Table,
  Text,
  TextInput,
  Toggle,
  useCanvasState,
  useHostTheme,
} from "cursor/canvas";

type Risk = "normal" | "warn" | "system";
type SockState = "listen" | "established" | "time_wait";
type Protocol = "tcp" | "udp";

type PortRow = {
  id: string;
  port: number;
  protocol: Protocol;
  state: SockState;
  process: string;
  pid: number;
  addr: string;
  risk: Risk;
};

type LogItem = {
  t: string;
  text: string;
  ok: boolean;
};

type Confirm = {
  pids: number[];
  ports: number[];
  names: string[];
  risk: Risk;
} | null;

const SEED: PortRow[] = [
  { id: "1", port: 5173, protocol: "tcp", state: "listen", process: "node.exe", pid: 18240, addr: "127.0.0.1", risk: "normal" },
  { id: "2", port: 1420, protocol: "tcp", state: "listen", process: "port-killer.exe", pid: 22011, addr: "127.0.0.1", risk: "normal" },
  { id: "3", port: 3000, protocol: "tcp", state: "listen", process: "node.exe", pid: 15408, addr: "0.0.0.0", risk: "normal" },
  { id: "4", port: 8080, protocol: "tcp", state: "listen", process: "java.exe", pid: 9102, addr: "0.0.0.0", risk: "normal" },
  { id: "5", port: 3306, protocol: "tcp", state: "listen", process: "mysqld.exe", pid: 4410, addr: "127.0.0.1", risk: "warn" },
  { id: "6", port: 5432, protocol: "tcp", state: "listen", process: "postgres.exe", pid: 5088, addr: "127.0.0.1", risk: "warn" },
  { id: "7", port: 9222, protocol: "tcp", state: "listen", process: "chrome.exe", pid: 13044, addr: "127.0.0.1", risk: "normal" },
  { id: "8", port: 443, protocol: "tcp", state: "listen", process: "nginx.exe", pid: 6700, addr: "0.0.0.0", risk: "warn" },
  { id: "9", port: 445, protocol: "tcp", state: "listen", process: "System", pid: 4, addr: "0.0.0.0", risk: "system" },
  { id: "10", port: 135, protocol: "tcp", state: "listen", process: "svchost.exe", pid: 892, addr: "0.0.0.0", risk: "system" },
  { id: "11", port: 53, protocol: "udp", state: "listen", process: "svchost.exe", pid: 1240, addr: "127.0.0.1", risk: "system" },
  { id: "12", port: 5173, protocol: "tcp", state: "established", process: "node.exe", pid: 18240, addr: "127.0.0.1 → 127.0.0.1:51244", risk: "normal" },
  { id: "13", port: 443, protocol: "tcp", state: "established", process: "chrome.exe", pid: 13044, addr: "192.168.1.8 → 142.250.4.80", risk: "normal" },
  { id: "14", port: 8080, protocol: "tcp", state: "time_wait", process: "—", pid: 0, addr: "127.0.0.1 → 127.0.0.1:51201", risk: "normal" },
  { id: "15", port: 11434, protocol: "tcp", state: "listen", process: "ollama.exe", pid: 19021, addr: "127.0.0.1", risk: "normal" },
];

const STATE_LABEL: Record<SockState, string> = {
  listen: "LISTEN",
  established: "ESTABLISHED",
  time_wait: "TIME_WAIT",
};

function nowClock() {
  const d = new Date();
  return [d.getHours(), d.getMinutes(), d.getSeconds()]
    .map((n) => String(n).padStart(2, "0"))
    .join(":");
}

function stateTone(s: SockState): "success" | "info" | "neutral" {
  if (s === "listen") return "success";
  if (s === "established") return "info";
  return "neutral";
}

function riskLabel(r: Risk) {
  if (r === "system") return "系统保护";
  if (r === "warn") return "需确认";
  return "普通";
}

export default function PortKillerPrototype() {
  const theme = useHostTheme();
  const [tab, setTab] = useCanvasState<"proto" | "ia" | "arch" | "mvp">("tab", "proto");
  const [rows, setRows] = useCanvasState<PortRow[]>("rows", SEED);
  const [query, setQuery] = useCanvasState("query", "");
  const [proto, setProto] = useCanvasState("proto", "all");
  const [stateF, setStateF] = useCanvasState("stateF", "all");
  const [auto, setAuto] = useCanvasState("auto", true);
  const [portInput, setPortInput] = useCanvasState("portInput", "");
  const [confirm, setConfirm] = useCanvasState<Confirm>("confirm", null);
  const [ackSystem, setAckSystem] = useCanvasState("ackSystem", false);
  const [toast, setToast] = useCanvasState("toast", "");
  const [log, setLog] = useCanvasState<LogItem[]>("log", [
    { t: "14:02:11", text: "结束 PID 17602 (node.exe)，释放 4173", ok: true },
  ]);

  const listenN = rows.filter((r) => r.state === "listen").length;
  const estN = rows.filter((r) => r.state === "established").length;
  const pidN = new Set(rows.filter((r) => r.pid > 0).map((r) => r.pid)).size;

  const filtered = rows.filter((r) => {
    if (proto !== "all" && r.protocol !== proto) return false;
    if (stateF !== "all" && r.state !== stateF) return false;
    const q = query.trim().toLowerCase();
    if (!q) return true;
    return (
      String(r.port).includes(q) ||
      r.process.toLowerCase().includes(q) ||
      String(r.pid).includes(q) ||
      r.addr.toLowerCase().includes(q)
    );
  });

  function openConfirm(targets: PortRow[]) {
    const live = targets.filter((r) => r.pid > 0);
    if (live.length === 0) {
      setToast("该条目没有可结束的进程（例如 TIME_WAIT）");
      return;
    }
    const pids = [...new Set(live.map((r) => r.pid))];
    const uniq = pids.map((pid) => live.find((r) => r.pid === pid)!);
    const risk: Risk = uniq.some((r) => r.risk === "system")
      ? "system"
      : uniq.some((r) => r.risk === "warn")
        ? "warn"
        : "normal";
    setAckSystem(false);
    setConfirm({
      pids,
      ports: [...new Set(live.map((r) => r.port))],
      names: uniq.map((r) => `${r.process}  PID ${r.pid}`),
      risk,
    });
  }

  function quickKill() {
    const n = Number(portInput);
    if (!Number.isInteger(n) || n < 1 || n > 65535) {
      setToast("请输入 1–65535 的端口号");
      return;
    }
    const hit = rows.filter((r) => r.port === n && r.pid > 0);
    if (hit.length === 0) {
      setToast(`端口 ${n} 当前没有进程占用`);
      return;
    }
    openConfirm(hit);
  }

  function doKill() {
    if (!confirm) return;
    if (confirm.risk === "system" && !ackSystem) return;
    const pids = new Set(confirm.pids);
    const ports = confirm.ports.join(", ");
    const names = confirm.names.join("；");
    setRows((prev) => prev.filter((r) => !pids.has(r.pid)));
    setLog((prev) => [
      {
        t: nowClock(),
        text: `结束 ${names}，释放端口 ${ports}`,
        ok: true,
      },
      ...prev,
    ]);
    setToast(`已结束进程，端口 ${ports} 应已释放`);
    setConfirm(null);
    setPortInput("");
    setAckSystem(false);
  }

  function resetDemo() {
    setRows(SEED);
    setToast("已恢复示例数据（原型专用）");
    setConfirm(null);
  }

  const tabBtn = (id: typeof tab, label: string) => (
    <Pill key={id} active={tab === id} onClick={() => setTab(id)}>
      {label}
    </Pill>
  );

  return (
    <Stack gap={20}>
      <Stack gap={6}>
        <H1>端口终结者</H1>
        <Text tone="secondary">
          Tauri + Vue + Rust 桌面工具的设计说明与可点击原型。数据为示例，操作为模拟结束进程。
        </Text>
      </Stack>

      <Row gap={8} wrap>
        {tabBtn("proto", "产品原型")}
        {tabBtn("ia", "信息架构")}
        {tabBtn("arch", "技术架构")}
        {tabBtn("mvp", "版本范围")}
      </Row>

      {tab === "proto" ? (
        <Stack gap={16}>
          <Callout tone="info" title="怎么试">
            在快速终结里输入 5173 或 445，或点表格里的「终结」。系统进程会要求额外确认。这是 Canvas 原型，可在聊天旁打开。
          </Callout>

          <div
            style={{
              border: `1px solid ${theme.stroke.primary}`,
              borderRadius: 8,
              background: theme.bg.chrome,
              overflow: "hidden",
            }}
          >
            <Row
              align="center"
              style={{
                padding: "8px 12px",
                background: theme.bg.elevated,
                borderBottom: `1px solid ${theme.stroke.tertiary}`,
              }}
            >
              <Text weight="semibold" size="small">
                端口终结者
              </Text>
              <Spacer />
              <Text size="small" tone="tertiary">
                920 × 640 · Windows
              </Text>
            </Row>

            <Stack gap={14} style={{ padding: 14 }}>
              <Grid columns={4} gap={10}>
                <Stat value={String(listenN)} label="监听中" />
                <Stat value={String(estN)} label="已建立" />
                <Stat value={String(pidN)} label="进程" />
                <Card>
                  <CardBody>
                    <Row align="center" gap={8}>
                      <Text size="small">自动刷新 5s</Text>
                      <Spacer />
                      <Toggle checked={auto} onChange={setAuto} />
                    </Row>
                  </CardBody>
                </Card>
              </Grid>

              <Row gap={8} align="center" wrap>
                <Text weight="semibold" size="small">
                  快速终结
                </Text>
                <TextInput
                  value={portInput}
                  onChange={setPortInput}
                  placeholder="端口，如 5173"
                  type="number"
                  style={{ width: 160 }}
                />
                <Button variant="primary" onClick={quickKill}>
                  终结
                </Button>
                <Button variant="ghost" onClick={resetDemo}>
                  重置示例
                </Button>
              </Row>

              {toast ? (
                <Callout tone="neutral" title="状态">
                  {toast}
                </Callout>
              ) : null}

              {confirm ? (
                <Card>
                  <CardHeader trailing={<Pill tone={confirm.risk === "system" ? "deleted" : confirm.risk === "warn" ? "warning" : "neutral"} size="sm">{riskLabel(confirm.risk)}</Pill>}>
                    确认结束进程
                  </CardHeader>
                  <CardBody>
                    <Stack gap={10}>
                      <Text>
                        将结束 {confirm.names.join("；")}，涉及端口 {confirm.ports.join(", ")}。无法撤销。
                      </Text>
                      {confirm.risk === "warn" ? (
                        <Callout tone="warning" title="警告端口">
                          可能是数据库、HTTPS 或远程服务。确认不是系统关键依赖后再结束。
                        </Callout>
                      ) : null}
                      {confirm.risk === "system" ? (
                        <Callout tone="danger" title="系统进程">
                          PID 4 / svchost 等默认保护。继续可能导致网络或系统异常。
                        </Callout>
                      ) : null}
                      {confirm.risk === "system" ? (
                        <Button
                          variant={ackSystem ? "secondary" : "ghost"}
                          onClick={() => setAckSystem(!ackSystem)}
                        >
                          {ackSystem ? "已勾选：我了解风险" : "点击确认：我了解风险"}
                        </Button>
                      ) : null}
                      <Row gap={8}>
                        <Button
                          variant="primary"
                          disabled={confirm.risk === "system" && !ackSystem}
                          onClick={doKill}
                        >
                          结束进程
                        </Button>
                        <Button
                          variant="ghost"
                          onClick={() => {
                            setConfirm(null);
                            setAckSystem(false);
                          }}
                        >
                          取消
                        </Button>
                      </Row>
                    </Stack>
                  </CardBody>
                </Card>
              ) : null}

              <Row gap={8} wrap align="center">
                <TextInput
                  value={query}
                  onChange={setQuery}
                  placeholder="搜索端口 / 进程 / PID"
                  style={{ flex: 1, minWidth: 180 }}
                />
                <Select
                  value={proto}
                  onChange={setProto}
                  options={[
                    { value: "all", label: "协议：全部" },
                    { value: "tcp", label: "TCP" },
                    { value: "udp", label: "UDP" },
                  ]}
                />
                <Select
                  value={stateF}
                  onChange={setStateF}
                  options={[
                    { value: "all", label: "状态：全部" },
                    { value: "listen", label: "LISTEN" },
                    { value: "established", label: "ESTABLISHED" },
                    { value: "time_wait", label: "TIME_WAIT" },
                  ]}
                />
              </Row>

              <Table
                stickyHeader
                striped
                headers={["端口", "协议", "状态", "进程", "PID", "地址", ""]}
                columnAlign={["right", "left", "left", "left", "right", "left", "right"]}
                rowTone={filtered.map((r) =>
                  r.risk === "system" ? "danger" : r.state === "listen" ? "success" : stateTone(r.state)
                )}
                rows={filtered.map((r) => [
                  <Text key={`p${r.id}`} weight="semibold" as="span">
                    {r.port}
                  </Text>,
                  r.protocol.toUpperCase(),
                  STATE_LABEL[r.state],
                  r.process,
                  r.pid || "—",
                  r.addr,
                  r.pid > 0 ? (
                    <Button key={`k${r.id}`} variant="secondary" onClick={() => openConfirm([r])}>
                      终结
                    </Button>
                  ) : (
                    <Text key={`n${r.id}`} size="small" tone="tertiary" as="span">
                      无进程
                    </Text>
                  ),
                ])}
                emptyMessage="没有匹配的端口"
              />

              <H3>最近操作</H3>
              <Table
                headers={["时间", "结果", "详情"]}
                rows={log.map((item) => [
                  item.t,
                  item.ok ? <Pill key={item.t} tone="success" size="sm">成功</Pill> : <Pill key={item.t} tone="deleted" size="sm">失败</Pill>,
                  item.text,
                ])}
              />
            </Stack>
          </div>
        </Stack>
      ) : null}

      {tab === "ia" ? (
        <Stack gap={14}>
          <H2>信息架构</H2>
          <Text>
            单窗口、无侧栏。三条路径汇入同一套「解析 PID → 确认 → 结束进程」。
          </Text>
          <Grid columns={3} gap={12}>
            <Card>
              <CardHeader>快速终结</CardHeader>
              <CardBody>
                <Text size="small">
                  用户已知道端口。输入数字 → <Code>resolve_port</Code> → 确认框列出进程 →{" "}
                  <Code>kill_process</Code>。
                </Text>
              </CardBody>
            </Card>
            <Card>
              <CardHeader>列表浏览</CardHeader>
              <CardBody>
                <Text size="small">
                  不知道端口时：刷新全表，按进程名/端口筛选，行内终结。LISTEN 默认靠前。
                </Text>
              </CardBody>
            </Card>
            <Card>
              <CardHeader>操作记录</CardHeader>
              <CardBody>
                <Text size="small">
                  会话内成功/失败。不落盘、不上传。失败要区分权限、已退出、受保护。
                </Text>
              </CardBody>
            </Card>
          </Grid>
          <H3>危险分级</H3>
          <Table
            headers={["级别", "例子", "交互"]}
            rows={[
              ["普通", "node / vite / java 开发端口", "一次确认"],
              ["警告", "3306、443、3389", "确认框加警告"],
              ["系统", "PID 4、svchost、135/445", "默认不可杀，需显式承担风险"],
            ]}
          />
        </Stack>
      ) : null}

      {tab === "arch" ? (
        <Stack gap={14}>
          <H2>技术架构</H2>
          <Text>
            UI 在 Vue，系统能力在 Rust。前端不调用 netstat/taskkill 字符串。
          </Text>
          <Table
            headers={["层", "职责", "要点"]}
            rows={[
              ["Vue 3", "表格、筛选、确认、快捷输入", "invoke 只传结构化参数"],
              ["Tauri IPC", "list_ports / resolve_port / kill_process", "错误用枚举，不用纯字符串"],
              ["Rust Windows", "iphlpapi 表 + TerminateProcess", "UTF-16 路径；PID 4 拒绝"],
              ["Rust Unix（后期）", "proc/sysctl + SIGTERM", "与 Windows 共用 PortRecord"],
            ]}
          />
          <H3>推荐 IPC</H3>
          <Text>
            快速终结拆成两步，避免一次命令静默杀光：先 <Code>resolve_port(5173)</Code> 给确认框，用户点确认后再{" "}
            <Code>kill_process({"{ pid, ports }"})</Code>。
          </Text>
          <Callout tone="warning" title="产品语义">
            「终结端口」实现为结束占用该端口的进程。不能保证只关 socket 而进程仍存活。
          </Callout>
          <H3>建议目录</H3>
          <Table
            headers={["路径", "内容"]}
            rows={[
              ["src/views/PortHome.vue", "主界面"],
              ["src/composables/usePortList.ts", "轮询 list_ports"],
              ["src/composables/useKill.ts", "确认与 kill_process"],
              ["src-tauri/src/platform/windows.rs", "TCP 表与结束进程"],
              ["src-tauri/src/risk.rs", "系统/警告端口名单"],
            ]}
          />
        </Stack>
      ) : null}

      {tab === "mvp" ? (
        <Stack gap={14}>
          <H2>版本范围</H2>
          <Grid columns={3} gap={12}>
            <Stat value="MVP" label="Windows TCP 列表 + 按端口/行结束 + 保护" />
            <Stat value="v1.1" label="UDP、提权启动、多选、复制" />
            <Stat value="v2" label="macOS/Linux、托盘、占用历史" />
          </Grid>
          <H3>MVP 验收</H3>
          <Table
            headers={["项", "通过标准"]}
            rows={[
              ["看见占用", "本机 LISTEN 的开发端口出现在表中，进程名正确"],
              ["输入终结", "输入 5173 能定位 node 并在确认后释放"],
              ["列表终结", "行按钮与快速终结走同一确认"],
              ["误触保护", "445 / PID 4 默认不能杀"],
              ["权限", "无管理员时显示 access_denied，而不是空白失败"],
              ["刷新", "5 秒自动刷新且不丢滚动位置"],
            ]}
          />
          <Text tone="secondary">
            完整文字说明在仓库 docs/DESIGN.md。实现顺序：先打通真数据 list_ports，再做杀进程。
          </Text>
        </Stack>
      ) : null}

      <Divider />
      <Text size="small" tone="tertiary">
        设计稿 · 端口终结者 · 示例连接为演示数据，非本机实时扫描
      </Text>
    </Stack>
  );
}
