<script setup lang="ts">
import { computed, onMounted, onUnmounted } from "vue";
import type { PortRecord, Risk } from "../types/port";

const props = defineProps<{
  targets: PortRecord[];
  busy: boolean;
}>();

const emit = defineEmits<{
  cancel: [];
  confirm: [force: boolean];
}>();

const ack = defineModel<boolean>("ack", { default: false });

const ports = computed(() => [...new Set(props.targets.map((t) => t.localPort))]);
const names = computed(() => {
  const seen = new Set<number>();
  return props.targets
    .filter((t) => {
      if (seen.has(t.pid)) return false;
      seen.add(t.pid);
      return true;
    })
    .map((t) => `${t.processName}  PID ${t.pid}`);
});

const risk = computed<Risk>(() => {
  if (props.targets.some((t) => t.risk === "system")) return "system";
  if (props.targets.some((t) => t.risk === "warn")) return "warn";
  return "normal";
});

const canConfirm = computed(() => {
  if (props.busy) return false;
  if (risk.value === "system") return ack.value;
  return true;
});

function onKey(e: KeyboardEvent) {
  if (e.key === "Escape") emit("cancel");
}

onMounted(() => window.addEventListener("keydown", onKey));
onUnmounted(() => window.removeEventListener("keydown", onKey));
</script>

<template>
  <div class="mask" @click.self="emit('cancel')">
    <div class="dialog" role="dialog" aria-modal="true">
      <div class="head">
        <h2>确认结束进程</h2>
        <span v-if="risk !== 'normal'" class="tag" :data-risk="risk">
          {{ risk === "system" ? "系统保护" : "需确认" }}
        </span>
      </div>
      <p class="body">
        将结束 {{ names.join("；") }}，涉及端口 {{ ports.join(", ") }}。无法撤销。
      </p>
      <p v-if="risk === 'warn'" class="warn">
        可能是数据库、HTTPS 或远程服务。确认不是系统关键依赖后再结束。
      </p>
      <p v-if="risk === 'system'" class="danger">
        系统进程默认保护。继续可能导致网络或系统异常。
      </p>
      <label v-if="risk === 'system'" class="ack">
        <input v-model="ack" type="checkbox" />
        我了解风险
      </label>
      <div class="actions">
        <button
          class="primary"
          :disabled="!canConfirm"
          @click="emit('confirm', risk === 'system')"
        >
          {{ busy ? "结束中…" : "结束进程" }}
        </button>
        <button class="ghost" :disabled="busy" @click="emit('cancel')">取消</button>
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
  z-index: 30;
  padding: 24px;
}
.dialog {
  width: min(480px, 100%);
  background: var(--bg-elevated);
  color: var(--text);
  border: 1px solid var(--stroke);
  border-radius: 8px;
  padding: 16px 18px 14px;
}
.head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  margin-bottom: 10px;
}
h2 {
  margin: 0;
  font-size: 15px;
  font-weight: 600;
  color: var(--text);
}
.tag {
  font-size: 11px;
  padding: 2px 8px;
  border-radius: 999px;
  border: 1px solid var(--stroke-strong);
  color: var(--text-muted);
}
.tag[data-risk="warn"] {
  color: var(--warn);
  border-color: var(--warn);
}
.tag[data-risk="system"] {
  color: var(--danger);
  border-color: var(--danger);
}
.body,
.warn,
.danger {
  margin: 0 0 10px;
  font-size: 13px;
  line-height: 1.5;
  color: var(--text);
}
.body {
  color: var(--text);
}
.warn {
  color: var(--warn);
}
.danger {
  color: var(--danger);
}
.ack {
  display: flex;
  align-items: center;
  gap: 8px;
  font-size: 13px;
  margin-bottom: 14px;
  color: var(--text);
}
.actions {
  display: flex;
  gap: 8px;
}
button {
  height: 30px;
  padding: 0 12px;
  border-radius: 6px;
  border: 1px solid var(--stroke-strong);
  background: var(--bg-input);
  color: var(--text);
  font: inherit;
  cursor: pointer;
}
button:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}
.primary {
  background: var(--accent);
  border-color: var(--accent);
  color: var(--accent-text);
}
.ghost {
  background: transparent;
}
</style>
