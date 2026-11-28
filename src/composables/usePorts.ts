import { computed, onMounted, onUnmounted, ref } from "vue";
import { invoke } from "../ipc";
import type { PortRecord } from "../types/port";

export function usePorts() {
  const rows = ref<PortRecord[]>([]);
  const loading = ref(false);
  const error = ref("");
  const query = ref("");
  const protocol = ref("all");
  const stateFilter = ref("listen");
  const autoRefresh = ref(true);

  const listenCount = computed(
    () => rows.value.filter((r) => r.state === "listen").length,
  );
  const establishedCount = computed(
    () => rows.value.filter((r) => r.state === "established").length,
  );
  const processCount = computed(
    () => new Set(rows.value.filter((r) => r.pid > 0).map((r) => r.pid)).size,
  );

  const filtered = computed(() => {
    const q = query.value.trim().toLowerCase();
    return rows.value.filter((r) => {
      if (protocol.value !== "all" && r.protocol !== protocol.value) return false;
      if (stateFilter.value !== "all" && r.state !== stateFilter.value) return false;
      if (!q) return true;
      if (/^\d+$/.test(q)) {
        const n = Number(q);
        return r.localPort === n || r.pid === n;
      }
      return (
        r.processName.toLowerCase().includes(q) ||
        r.localAddr.toLowerCase().includes(q) ||
        (r.remoteAddr ?? "").toLowerCase().includes(q)
      );
    });
  });

  async function refresh() {
    loading.value = true;
    try {
      const list = await invoke<PortRecord[]>("list_ports", {
        protocol: "all",
      });
      rows.value = list;
      error.value = "";
    } catch (e) {
      error.value = e instanceof Error ? e.message : String(e);
    } finally {
      loading.value = false;
    }
  }

  function removePid(pid: number) {
    rows.value = rows.value.filter((r) => r.pid !== pid);
  }

  let timer: ReturnType<typeof setInterval> | undefined;
  const paused = ref(false);

  onMounted(() => {
    void refresh();
    timer = setInterval(() => {
      if (autoRefresh.value && !paused.value) void refresh();
    }, 5000);
  });

  onUnmounted(() => {
    if (timer) clearInterval(timer);
  });

  return {
    rows,
    loading,
    error,
    query,
    protocol,
    stateFilter,
    autoRefresh,
    paused,
    listenCount,
    establishedCount,
    processCount,
    filtered,
    refresh,
    removePid,
  };
}
