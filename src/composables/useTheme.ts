import { computed, onMounted, onUnmounted, ref, watch } from "vue";

export type ThemeMode = "system" | "light" | "dark";

const STORAGE_KEY = "port-killer-theme";

function prefersDark() {
  return window.matchMedia("(prefers-color-scheme: dark)").matches;
}

function apply(resolved: "light" | "dark") {
  document.documentElement.dataset.theme = resolved;
  document.documentElement.style.colorScheme = resolved;
}

export function useTheme() {
  const mode = ref<ThemeMode>("system");
  const systemDark = ref(prefersDark());
  let media: MediaQueryList | undefined;

  const resolved = computed<"light" | "dark">(() => {
    if (mode.value === "system") return systemDark.value ? "dark" : "light";
    return mode.value;
  });

  watch(resolved, apply, { immediate: true });
  watch(mode, (v) => localStorage.setItem(STORAGE_KEY, v));

  const onSystemChange = () => {
    if (media) systemDark.value = media.matches;
  };

  onMounted(() => {
    const saved = localStorage.getItem(STORAGE_KEY);
    if (saved === "light" || saved === "dark" || saved === "system") {
      mode.value = saved;
    }
    media = window.matchMedia("(prefers-color-scheme: dark)");
    systemDark.value = media.matches;
    media.addEventListener("change", onSystemChange);
  });

  onUnmounted(() => {
    media?.removeEventListener("change", onSystemChange);
  });

  return { mode, resolved };
}
