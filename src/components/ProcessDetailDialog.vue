<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import { invoke } from "../ipc";
import type { PortRecord, ProcessDetail } from "../types/port";
import { RISK_LABEL, STATE_LABEL } from "../types/port";

const props = defineProps<{
  row: PortRecord;
  related: PortRecord[];
  elevated?: boolean;
}>();

const emit = defineEmits<{
  close: [];
  kill: [];
}>();

const detail = ref<ProcessDetail | null>(null);
const loadError = ref("");
const loading = ref(false);

const canKill = computed(() => props.row.pid > 0);
const copied = ref(false);
const copyError = ref("");
const commandLine = computed(() => detail.value?.commandLine?.trim() || "");
const commandHint = computed(() => {
  if (commandLine.value) return "";
  if (loading.value) return "";
  if (props.elevated) return "未能读取启动命令。";
  return "未能读取启动命令。请点右上角「管理员运行」，无需再用管理员 CMD 启动。";
});

function dash(v: string | number | null | undefined) {
  if (v == null || v === "") return "—";
  return String(v);
}

function buildCopyText() {
  const d = detail.value;
  const ports = props.related
    .map(
      (item) =>
        `${item.localPort} · ${item.protocol.toUpperCase()} · ${STATE_LABEL[item.state] ?? item.state}`,
    )
    .join("\n");
  return [
    `进程: ${props.row.processName}`,
    `PID: ${props.row.pid || "—"}`,
    `端口: ${props.row.localPort}`,
    `风险: ${RISK_LABEL[props.row.risk]}`,
    `协议 / 状态: ${props.row.protocol.toUpperCase()} · ${STATE_LABEL[props.row.state] ?? props.row.state}`,
    `本地 / 对端: ${formatAddr(props.row)}`,
    `程序路径: ${dash(d?.exePath || props.row.processPath)}`,
    `启动命令: ${dash(d?.commandLine)}`,
    `工作目录: ${dash(d?.workingDir)}`,
    `用户: ${dash(d?.user)}`,
    `父进程 PID: ${dash(d?.parentPid)}`,
    `启动时间: ${formatTime(d?.startedAt ?? null)}`,
    `内存: ${formatMem(d?.memoryBytes ?? null)}`,
    ports ? `同进程占用的端口:\n${ports}` : "",
  ]
    .filter((line) => line !== "")
    .join("\n");
}

async function copyDetail() {
  copyError.value = "";
  const text = buildCopyText();
  try {
    await invoke("copy_text", { text });
    copied.value = true;
    window.setTimeout(() => {
      copied.value = false;
    }, 1600);
  } catch (e) {
    try {
      await navigator.clipboard.writeText(text);
      copied.value = true;
      window.setTimeout(() => {
        copied.value = false;
      }, 1600);
    } catch {
      copyError.value = e instanceof Error ? e.message : String(e);
    }
  }
}

function formatAddr(row: PortRecord) {
  if (row.remoteAddr && row.remotePort != null) {
    const remote = row.remoteAddr.includes(":")
      ? `[${row.remoteAddr}]:${row.remotePort}`
      : `${row.remoteAddr}:${row.remotePort}`;
    return `${row.localAddr} → ${remote}`;
  }
  return row.localAddr;
}

function formatTime(unix: number | null) {
  if (!unix) return "—";
  const d = new Date(unix * 1000);
  if (Number.isNaN(d.getTime())) return "—";
  return d.toLocaleString();
}

function formatMem(bytes: number | null) {
  if (bytes == null || bytes <= 0) return "—";
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
}

async function load() {
  if (props.row.pid <= 0) {
    detail.value = null;
    loadError.value = "该条目没有关联进程";
    return;
  }
  loading.value = true;
  loadError.value = "";
  try {
    detail.value = await invoke<ProcessDetail>("process_detail", {
      pid: props.row.pid,
    });
  } catch (e) {
    detail.value = null;
    loadError.value = e instanceof Error ? e.message : String(e);
  } finally {
    loading.value = false;
  }
}

function onKey(e: KeyboardEvent) {
  if (e.key === "Escape") emit("close");
}

watch(() => props.row.pid, load, { immediate: true });
onMounted(() => window.addEventListener("keydown", onKey));
onUnmounted(() => window.removeEventListener("keydown", onKey));
</script>

<template>
  <div class="mask" @click.self="emit('close')">
    <div class="dialog" role="dialog" aria-modal="true">
      <div class="head">
        <div>
          <h2>{{ row.processName }}</h2>
          <p>PID {{ row.pid || "—" }} · 端口 {{ row.localPort }}</p>
        </div>
        <span class="tag" :data-risk="row.risk">{{ RISK_LABEL[row.risk] }}</span>
      </div>

      <p v-if="loading" class="muted">正在读取进程信息…</p>
      <p v-else-if="loadError" class="danger">{{ loadError }}</p>

      <dl>
        <div>
          <dt>协议 / 状态</dt>
          <dd>{{ row.protocol.toUpperCase() }} · {{ STATE_LABEL[row.state] ?? row.state }}</dd>
        </div>
        <div>
          <dt>本地 / 对端</dt>
          <dd class="wrap">{{ formatAddr(row) }}</dd>
        </div>
        <div>
          <dt>程序路径</dt>
          <dd class="wrap">{{ detail?.exePath || row.processPath || "—" }}</dd>
        </div>
        <div>
          <dt>启动命令</dt>
          <dd class="cmd" :class="{ missing: !commandLine }">
            {{ commandLine || commandHint }}
          </dd>
        </div>
        <div>
          <dt>工作目录</dt>
          <dd class="wrap">{{ detail?.workingDir || "—" }}</dd>
        </div>
        <div>
          <dt>用户</dt>
          <dd>{{ detail?.user || "—" }}</dd>
        </div>
        <div>
          <dt>父进程 PID</dt>
          <dd>{{ detail?.parentPid ?? "—" }}</dd>
        </div>
        <div>
          <dt>启动时间</dt>
          <dd>{{ formatTime(detail?.startedAt ?? null) }}</dd>
        </div>
        <div>
          <dt>内存</dt>
          <dd>{{ formatMem(detail?.memoryBytes ?? null) }}</dd>
        </div>
      </dl>

      <h3 v-if="related.length">同进程占用的端口</h3>
      <ul v-if="related.length" class="ports">
        <li v-for="item in related" :key="item.id">
          {{ item.localPort }} · {{ item.protocol.toUpperCase() }} ·
          {{ STATE_LABEL[item.state] ?? item.state }}
        </li>
      </ul>

      <p v-if="copyError" class="danger">{{ copyError }}</p>
      <div class="actions">
        <button class="primary" :disabled="!canKill" @click="emit('kill')">终结此进程</button>
        <button class="ghost" :disabled="loading" @click="copyDetail">
          {{ copied ? "已复制" : "复制详情" }}
        </button>
        <button class="ghost" @click="emit('close')">关闭</button>
      </div>
    </div>
  </div>
</template>

<style scoped>
.mask {
  position: fixed;
  inset: 0;
  background: var(--overlay);
  display: flex;
  align-items: center;
  justify-content: center;
  z-index: 20;
  padding: 24px;
}
.dialog {
  width: min(560px, 100%);
  max-height: min(88vh, 720px);
  overflow: auto;
  background: var(--bg-elevated);
  color: var(--text);
  border: 1px solid var(--stroke);
  border-radius: 8px;
  padding: 16px 18px 14px;
}
.head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px;
  margin-bottom: 12px;
}
h2 {
  margin: 0;
  font-size: 16px;
  color: var(--text);
}
.head p {
  margin: 4px 0 0;
  color: var(--text-muted);
  font-size: 12px;
}
.tag {
  font-size: 11px;
  padding: 2px 8px;
  border-radius: 999px;
  border: 1px solid var(--stroke-strong);
  color: var(--text-muted);
  white-space: nowrap;
}
.tag[data-risk="warn"] {
  color: var(--warn);
  border-color: var(--warn);
}
.tag[data-risk="system"] {
  color: var(--danger);
  border-color: var(--danger);
}
.muted {
  color: var(--text-muted);
}
.danger {
  color: var(--danger);
}
dl {
  margin: 0;
  display: grid;
  gap: 8px;
}
dl > div {
  display: grid;
  grid-template-columns: 92px 1fr;
  gap: 8px;
  align-items: start;
}
dt {
  color: var(--text-muted);
  font-size: 12px;
}
dd {
  margin: 0;
  color: var(--text);
  font-size: 13px;
  word-break: break-all;
}
.cmd {
  font-family: Consolas, "Cascadia Mono", "Sarasa Mono SC", monospace;
  font-size: 12px;
  line-height: 1.45;
  background: var(--bg-table);
  border: 1px solid var(--stroke);
  border-radius: 6px;
  padding: 8px;
  white-space: pre-wrap;
}
.cmd.missing {
  color: var(--text-muted);
  font-family: inherit;
}
h3 {
  margin: 14px 0 6px;
  font-size: 12px;
  color: var(--text-muted);
}
.ports {
  margin: 0 0 12px;
  padding: 0;
  list-style: none;
  color: var(--text);
  font-size: 12px;
}
.ports li {
  padding: 2px 0;
}
.actions {
  display: flex;
  gap: 8px;
  margin-top: 12px;
  flex-wrap: wrap;
}
button {
  height: 30px;
  padding: 0 12px;
  border-radius: 6px;
  border: 1px solid var(--stroke-strong);
  background: var(--bg-input);
  color: var(--text);
}
.primary {
  background: var(--accent);
  border-color: var(--accent);
  color: var(--accent-text);
}
.primary:disabled {
  opacity: 0.45;
}
.ghost {
  background: transparent;
}
</style>
