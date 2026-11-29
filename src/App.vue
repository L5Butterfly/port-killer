<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import { invoke } from "./ipc";
import ConfirmKillDialog from "./components/ConfirmKillDialog.vue";
import ProcessDetailDialog from "./components/ProcessDetailDialog.vue";
import { usePorts } from "./composables/usePorts";
import { useTheme } from "./composables/useTheme";
import type { KillResult, LogItem, PortRecord } from "./types/port";
import { STATE_LABEL } from "./types/port";

const { mode } = useTheme();

const {
  rows,
  filtered,
  loading,
  error,
  query,
  protocol,
  stateFilter,
  autoRefresh,
  listenCount,
  establishedCount,
  processCount,
  refresh,
  paused,
  removePid,
} = usePorts();
const LOG_KEY = "port-killer.operation-log";
const LOG_MAX = 100;

function loadLog(): LogItem[] {
  try {
    const raw = localStorage.getItem(LOG_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw) as unknown;
    if (!Array.isArray(parsed)) return [];
    return parsed
      .filter(
        (item): item is LogItem =>
          !!item &&
          typeof item === "object" &&
          typeof (item as LogItem).t === "string" &&
          typeof (item as LogItem).text === "string" &&
          typeof (item as LogItem).ok === "boolean",
      )
      .slice(0, LOG_MAX);
  } catch {
    return [];
  }
}

const portInput = ref("");
const toast = ref("");
const log = ref<LogItem[]>(loadLog());
const confirmTargets = ref<PortRecord[] | null>(null);
const detailRow = ref<PortRecord | null>(null);
const ackSystem = ref(false);
const killing = ref(false);
const elevated = ref(false);
const elevating = ref(false);

onMounted(async () => {
  try {
    elevated.value = await invoke<boolean>("is_elevated");
  } catch {
    elevated.value = false;
  }
});

async function elevate() {
  elevating.value = true;
  try {
    await invoke("relaunch_elevated");
  } catch (e) {
    toast.value = e instanceof Error ? e.message : String(e);
  } finally {
    elevating.value = false;
  }
}

const relatedPorts = computed(() => {
  if (!detailRow.value || detailRow.value.pid <= 0) return [];
  const pid = detailRow.value.pid;
  return rows.value.filter((r) => r.pid === pid);
});

const canQuickKill = computed(() => {
  const n = Number(portInput.value);
  return Number.isInteger(n) && n >= 1 && n <= 65535;
});

function clock() {
  const d = new Date();
  const day = [d.getFullYear(), d.getMonth() + 1, d.getDate()]
    .map((n) => String(n).padStart(2, "0"))
    .join("-");
  const time = [d.getHours(), d.getMinutes(), d.getSeconds()]
    .map((n) => String(n).padStart(2, "0"))
    .join(":");
  return `${day} ${time}`;
}

function pushLog(ok: boolean, text: string) {
  log.value = [{ t: clock(), ok, text }, ...log.value].slice(0, LOG_MAX);
}

function clearLog() {
  if (log.value.length === 0) return;
  log.value = [];
}

watch(
  log,
  (items) => {
    try {
      localStorage.setItem(LOG_KEY, JSON.stringify(items));
    } catch {
      /* ignore quota */
    }
  },
  { deep: true },
);

function formatAddr(row: PortRecord) {
  if (row.remoteAddr && row.remotePort != null) {
    const remote = row.remoteAddr.includes(":")
      ? `[${row.remoteAddr}]:${row.remotePort}`
      : `${row.remoteAddr}:${row.remotePort}`;
    return `${row.localAddr} → ${remote}`;
  }
  return row.localAddr;
}

function openConfirm(targets: PortRecord[]) {
  const live = targets.filter((r) => r.pid > 0);
  if (live.length === 0) {
    toast.value = "该条目没有可结束的进程（例如 TIME_WAIT）";
    return;
  }
  ackSystem.value = false;
  paused.value = true;
  confirmTargets.value = live;
}

async function quickKill() {
  if (!canQuickKill.value) {
    toast.value = "请输入 1–65535 的端口号";
    return;
  }
  const port = Number(portInput.value);
  try {
    const hit = await invoke<PortRecord[]>("resolve_port", { port });
    if (hit.length === 0) {
      toast.value = `端口 ${port} 当前没有进程占用`;
      return;
    }
    openConfirm(hit);
  } catch (e) {
    toast.value = e instanceof Error ? e.message : String(e);
  }
}

function cancelConfirm() {
  confirmTargets.value = null;
  ackSystem.value = false;
  if (!detailRow.value) paused.value = false;
}

function openDetail(row: PortRecord) {
  paused.value = true;
  detailRow.value = row;
}

function closeDetail() {
  detailRow.value = null;
  if (!confirmTargets.value) paused.value = false;
}

async function confirmKill(force: boolean) {
  const targets = confirmTargets.value;
  if (!targets) return;
  const pids = [...new Set(targets.map((t) => t.pid))];
  const involvedPorts = [...new Set(targets.map((t) => t.localPort))];
  killing.value = true;
  try {
    for (const pid of pids) {
      const related = targets.filter((t) => t.pid === pid);
      const name = related[0]?.processName ?? `PID ${pid}`;
      const result = await invoke<KillResult>("kill_process", {
        pid,
        ports: related.map((t) => t.localPort),
        force,
      });
      if (result.ok) {
        removePid(pid);
        pushLog(true, `结束 ${name} (PID ${pid})，释放端口 ${involvedPorts.join(", ")}`);
        toast.value = result.message;
      } else {
        pushLog(false, result.message);
        toast.value = result.message;
      }
    }
    cancelConfirm();
    closeDetail();
    portInput.value = "";
    await refresh();
  } catch (e) {
    const msg = e instanceof Error ? e.message : String(e);
    toast.value = msg;
    pushLog(false, msg);
  } finally {
    killing.value = false;
  }
}

function onRowKill(row: PortRecord) {
  openConfirm([row]);
}
</script>

<template>
  <div class="app">
    <header class="top">
      <div>
        <h1>端口终结者</h1>
        <p>查看本机占用并结束进程 · 双击一行查看详情</p>
      </div>
      <div class="toolbar">
        <span v-if="elevated" class="elevated">管理员</span>
        <button
          v-else
          class="ghost"
          :disabled="elevating"
          title="以管理员身份重新打开，才能读取服务进程启动命令"
          @click="elevate"
        >
          {{ elevating ? "请求权限…" : "管理员运行" }}
        </button>
        <label class="auto">
          外观
          <select v-model="mode">
            <option value="system">跟随系统</option>
            <option value="light">浅色</option>
            <option value="dark">深色</option>
          </select>
        </label>
        <label class="auto">
          自动刷新 5s
          <input v-model="autoRefresh" type="checkbox" />
        </label>
      </div>
    </header>

    <section class="stats">
      <div class="stat">
        <span>监听中</span>
        <strong>{{ listenCount }}</strong>
      </div>
      <div class="stat">
        <span>已建立</span>
        <strong>{{ establishedCount }}</strong>
      </div>
      <div class="stat">
        <span>进程</span>
        <strong>{{ processCount }}</strong>
      </div>
      <button class="ghost" :disabled="loading" @click="refresh()">
        {{ loading ? "刷新中…" : "刷新" }}
      </button>
    </section>

    <section class="quick">
      <span class="label">快速终结</span>
      <input
        class="port-input"
        v-model="portInput"
        type="number"
        min="1"
        max="65535"
        placeholder="端口，如 5173"
        @keydown.enter="quickKill"
      />
      <button class="primary" :disabled="!canQuickKill" @click="quickKill">终结</button>
    </section>

    <p v-if="toast" class="toast">{{ toast }}</p>
    <p v-if="error" class="error">{{ error }}</p>

    <section class="filters">
      <input v-model="query" placeholder="精确端口 / 进程名 / PID" />
      <select v-model="protocol">
        <option value="all">协议：全部</option>
        <option value="tcp">TCP</option>
        <option value="udp">UDP</option>
      </select>
      <select v-model="stateFilter">
        <option value="all">状态：全部</option>
        <option value="listen">LISTEN</option>
        <option value="established">ESTABLISHED</option>
        <option value="time_wait">TIME_WAIT</option>
      </select>
    </section>

    <div class="table-wrap">
      <table>
        <thead>
          <tr>
            <th>端口</th>
            <th>协议</th>
            <th>状态</th>
            <th>进程</th>
            <th class="num">PID</th>
            <th>地址</th>
            <th></th>
          </tr>
        </thead>
        <tbody>
          <tr
            v-for="row in filtered"
            :key="row.id"
            title="双击查看进程详情"
            @dblclick="openDetail(row)"
          >
            <td class="port">{{ row.localPort }}</td>
            <td>{{ row.protocol.toUpperCase() }}</td>
            <td>{{ STATE_LABEL[row.state] ?? row.state }}</td>
            <td :title="row.processPath ?? ''">{{ row.processName }}</td>
            <td class="num">{{ row.pid || "—" }}</td>
            <td class="addr">{{ formatAddr(row) }}</td>
            <td class="act">
              <button
                v-if="row.pid > 0"
                class="row-btn"
                @click.stop="onRowKill(row)"
                @dblclick.stop
              >
                终结
              </button>
              <span v-else class="muted">无进程</span>
            </td>
          </tr>
          <tr v-if="filtered.length === 0">
            <td colspan="7" class="empty">没有匹配的端口</td>
          </tr>
        </tbody>
      </table>
    </div>

    <section class="log">
      <div class="log-head">
        <h2>最近操作</h2>
        <button
          type="button"
          class="ghost log-clear"
          :disabled="log.length === 0"
          title="清除全部操作记录"
          @click="clearLog"
        >
          清除
        </button>
      </div>
      <ul v-if="log.length">
        <li v-for="item in log" :key="item.t + item.text">
          <span class="time">{{ item.t }}</span>
          <span :class="item.ok ? 'ok' : 'fail'">{{ item.ok ? "成功" : "失败" }}</span>
          <span>{{ item.text }}</span>
        </li>
      </ul>
      <p v-else class="muted log-empty">还没有操作记录</p>
    </section>

    <ProcessDetailDialog
      v-if="detailRow"
      :row="detailRow"
      :related="relatedPorts"
      :elevated="elevated"
      @close="closeDetail"
      @kill="openConfirm([detailRow])"
    />

    <ConfirmKillDialog
      v-if="confirmTargets"
      v-model:ack="ackSystem"
      :targets="confirmTargets"
      :busy="killing"
      @cancel="cancelConfirm"
      @confirm="confirmKill"
    />
  </div>
</template>

<style scoped>
.app {
  height: 100%;
  display: flex;
  flex-direction: column;
  padding: 14px 16px 12px;
  gap: 10px;
  min-height: 0;
  color: var(--text);
  background: var(--bg);
}
.top {
  display: flex;
  justify-content: space-between;
  align-items: flex-start;
  gap: 12px;
}
.toolbar {
  display: flex;
  align-items: center;
  gap: 12px;
  flex-wrap: wrap;
}
.elevated {
  font-size: 11px;
  padding: 2px 8px;
  border-radius: 999px;
  border: 1px solid var(--accent);
  color: var(--accent);
}
h1 {
  margin: 0;
  font-size: 18px;
  font-weight: 650;
  color: var(--text);
}
.top p {
  margin: 2px 0 0;
  color: var(--text-muted);
  font-size: 12px;
}
.auto {
  display: flex;
  align-items: center;
  gap: 8px;
  color: var(--text);
  font-size: 12px;
}
.stats,
.quick,
.filters {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
}
.stat {
  display: inline-flex;
  align-items: baseline;
  gap: 6px;
  padding: 5px 12px;
  border: 1px solid var(--stroke);
  border-radius: 6px;
  background: var(--bg-elevated);
  font-size: 12px;
}
.stat strong {
  font-size: 14px;
  font-variant-numeric: tabular-nums;
  color: var(--text);
}
.stat span {
  color: var(--text-muted);
}
.label {
  font-weight: 600;
  font-size: 12px;
  color: var(--text);
}
input,
select,
.ghost,
.primary,
.row-btn {
  height: 30px;
  border-radius: 6px;
  border: 1px solid var(--stroke-strong);
  background: var(--bg-input);
  color: var(--text);
  padding: 0 10px;
}
.filters input {
  flex: 1;
  min-width: 180px;
}
.port-input {
  width: 220px;
  min-width: 220px;
}
.primary {
  background: var(--accent);
  border-color: var(--accent);
  color: var(--accent-text);
}
.primary:disabled,
.ghost:disabled {
  opacity: 0.45;
}
.ghost {
  background: transparent;
  color: var(--text);
}
.toast {
  margin: 0;
  font-size: 12px;
  color: var(--text);
}
.error {
  margin: 0;
  font-size: 12px;
  color: var(--danger);
}
.table-wrap {
  flex: 1;
  min-height: 0;
  overflow: auto;
  border: 1px solid var(--stroke);
  border-radius: 8px;
  background: var(--bg-table);
}
table {
  width: 100%;
  border-collapse: collapse;
  font-size: 12px;
  color: var(--text);
}
th,
td {
  text-align: left;
  padding: 7px 8px;
  border-bottom: 1px solid var(--stroke);
  white-space: nowrap;
}
th {
  position: sticky;
  top: 0;
  background: var(--bg-header);
  color: var(--text-muted);
  font-weight: 600;
  z-index: 1;
}
tbody tr {
  cursor: pointer;
}
tbody tr:hover {
  background: var(--bg-hover);
}
.num {
  text-align: right;
  font-variant-numeric: tabular-nums;
}
.port {
  font-weight: 650;
}
.addr {
  max-width: 280px;
  overflow: hidden;
  text-overflow: ellipsis;
}
.act {
  text-align: right;
}
.row-btn {
  height: 24px;
  padding: 0 8px;
  cursor: pointer;
}
.muted,
.empty {
  color: var(--text-muted);
  text-align: center;
}
.log {
  max-height: 120px;
  overflow: auto;
  color: var(--text);
}
.log-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  margin-bottom: 4px;
}
.log-head h2 {
  margin: 0;
}
.log-clear {
  height: 22px;
  padding: 0 8px;
  font-size: 11px;
  cursor: pointer;
}
.log-empty {
  text-align: left;
}
h2 {
  margin: 0 0 4px;
  font-size: 12px;
  color: var(--text-muted);
  font-weight: 600;
}
ul {
  list-style: none;
  margin: 0;
  padding: 0;
}
li {
  display: flex;
  gap: 8px;
  font-size: 12px;
  padding: 2px 0;
}
.time {
  color: var(--text-muted);
  font-variant-numeric: tabular-nums;
}
.ok {
  color: var(--ok);
}
.fail {
  color: var(--danger);
}
</style>
