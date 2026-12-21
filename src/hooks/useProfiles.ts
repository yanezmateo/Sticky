import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  DEFAULT_APP_SETTINGS,
  createDefaultProfile,
  type AppSettings,
  type OutputMode,
  type Profile,
  type ResolvedTheme,
  type ThemeMode,
} from "../types/protocol";

function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

function getSystemTheme(): ResolvedTheme {
  if (typeof window === "undefined" || !window.matchMedia) return "dark";
  return window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
}

const THEME_CACHE_KEY = "sticky.theme";
const LANG_CACHE_KEY = "sticky.lang";

function readCachedTheme(): ThemeMode | null {
  try {
    const val = window.localStorage.getItem(THEME_CACHE_KEY);
    if (val === "dark" || val === "light" || val === "system") return val;
  } catch {
    // Ignore storage errors
  }
  return null;
}

function writeCachedTheme(theme: ThemeMode): void {
  try {
    window.localStorage.setItem(THEME_CACHE_KEY, theme);
  } catch {
    // Ignore storage errors
  }
}

function readCachedLang(): "es" | "en" | null {
  try {
    const val = window.localStorage.getItem(LANG_CACHE_KEY);
    if (val === "es" || val === "en") return val;
  } catch {
    // Ignore storage errors
  }
  return null;
}

function writeCachedLang(lang: "es" | "en"): void {
  try {
    window.localStorage.setItem(LANG_CACHE_KEY, lang);
  } catch {
    // Ignore storage errors
  }
}

function createInitialSettings(): AppSettings {
  const cachedTheme = readCachedTheme();
  const cachedLang = readCachedLang();
  return {
    ...DEFAULT_APP_SETTINGS,
    ...(cachedTheme ? { theme: cachedTheme } : {}),
    ...(cachedLang ? { language: cachedLang } : {}),
  };
}

function resolveTheme(mode: ThemeMode, systemTheme: ResolvedTheme): ResolvedTheme {
  return mode === "system" ? systemTheme : mode;
}

export function useProfiles() {
  const [profiles, setProfiles] = useState<Profile[]>(() => [createDefaultProfile()]);
  const [activeProfile, setActiveProfile] = useState<Profile>(() => createDefaultProfile());
  const [settings, setSettings] = useState<AppSettings>(createInitialSettings);
  const [systemTheme, setSystemTheme] = useState<ResolvedTheme>(getSystemTheme);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const saveTimerRef = useRef<number | null>(null);
  const pendingProfileRef = useRef<Profile | null>(null);
  const activeProfileRef = useRef<Profile>(activeProfile);
  activeProfileRef.current = activeProfile;
  const settingsRef = useRef<AppSettings>(settings);
  const settingsReqIdRef = useRef(0);

  const resolvedTheme = resolveTheme(settings.theme, systemTheme);

  // Sync Tailwind v4 `.dark` class on <html> atomically before paint
  useLayoutEffect(() => {
    const root = document.documentElement;
    root.classList.add("theme-switching");
    root.classList.toggle("dark", resolvedTheme === "dark");
    root.style.colorScheme = resolvedTheme;
    void root.offsetHeight;
    const raf = window.requestAnimationFrame(() => {
      root.classList.remove("theme-switching");
    });
    return () => window.cancelAnimationFrame(raf);
  }, [resolvedTheme]);

  // Listen to OS color-scheme changes when theme === "system"
  useEffect(() => {
    if (typeof window === "undefined" || !window.matchMedia) return;
    const mq = window.matchMedia("(prefers-color-scheme: dark)");
    const handler = (ev: MediaQueryListEvent) => {
      setSystemTheme(ev.matches ? "dark" : "light");
    };
    mq.addEventListener("change", handler);
    return () => mq.removeEventListener("change", handler);
  }, []);

  const flushPendingSave = useCallback(async () => {
    if (saveTimerRef.current !== null) {
      window.clearTimeout(saveTimerRef.current);
      saveTimerRef.current = null;
    }
    const pending = pendingProfileRef.current;
    pendingProfileRef.current = null;
    if (!pending || !isTauriRuntime()) return;
    try {
      const saved = await invoke<Profile>("save_profile", { profile: pending });
      const latestPending = pendingProfileRef.current as Profile | null;
      if (latestPending?.id !== saved.id) {
        setProfiles((prev) => prev.map((p) => (p.id === saved.id ? saved : p)));
      }
    } catch (err) {
      console.error("save_profile failed:", err);
      setError(String(err));
    }
  }, []);

  const refreshAll = useCallback(async () => {
    if (!isTauriRuntime()) {
      setLoading(false);
      return;
    }
    try {
      const [list, active, loadedSettings] = await Promise.all([
        invoke<Profile[]>("list_profiles"),
        invoke<Profile>("get_active_profile"),
        invoke<AppSettings>("get_settings"),
      ]);
      setProfiles(list);
      activeProfileRef.current = active;
      setActiveProfile(active);
      settingsRef.current = loadedSettings;
      writeCachedTheme(loadedSettings.theme);
      writeCachedLang(loadedSettings.language);
      setSettings(loadedSettings);
      setError(null);
    } catch (err) {
      console.error("Failed to load profiles/settings:", err);
      setError(String(err));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    refreshAll();
  }, [refreshAll]);

  // Cleanup debounce timer on unmount
  useEffect(() => {
    return () => {
      if (saveTimerRef.current !== null) {
        window.clearTimeout(saveTimerRef.current);
      }
    };
  }, []);

  // Listen to automatic profile switches from the Rust Watcher
  useEffect(() => {
    if (!isTauriRuntime()) return;
    let unlisten: (() => void) | null = null;
    let cancelled = false;

    listen<string>("profile-switched", async (event) => {
      const nextId = event.payload;
      try {
        const [list, active] = await Promise.all([
          invoke<Profile[]>("list_profiles"),
          invoke<Profile>("get_active_profile"),
        ]);
        if (cancelled) return;
        setProfiles(list);
        if (active.id === nextId || active) {
          setActiveProfile(active);
        }
      } catch (err) {
        console.error("Failed handling profile-switched event:", err);
      }
    }).then((fn) => {
      if (cancelled) {
        fn();
      } else {
        unlisten = fn;
      }
    });

    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);

  const updateActiveProfile = useCallback(
    (updater: (prev: Profile) => Profile, options?: { immediate?: boolean }) => {
      const next = updater(activeProfileRef.current);
      activeProfileRef.current = next;
      pendingProfileRef.current = next;
      setActiveProfile(next);
      setProfiles((list) => list.map((p) => (p.id === next.id ? next : p)));

      if (saveTimerRef.current !== null) {
        window.clearTimeout(saveTimerRef.current);
        saveTimerRef.current = null;
      }

      if (options?.immediate) {
        void flushPendingSave();
      } else {
        saveTimerRef.current = window.setTimeout(() => {
          saveTimerRef.current = null;
          void flushPendingSave();
        }, 80);
      }
    },
    [flushPendingSave],
  );

  const saveProfileNow = useCallback(async (profile: Profile) => {
    if (saveTimerRef.current !== null) {
      window.clearTimeout(saveTimerRef.current);
      saveTimerRef.current = null;
    }
    pendingProfileRef.current = null;
    setProfiles((prev) => {
      const exists = prev.some((p) => p.id === profile.id);
      return exists
        ? prev.map((p) => (p.id === profile.id ? profile : p))
        : [...prev, profile];
    });
    if (activeProfileRef.current.id === profile.id) {
      setActiveProfile(profile);
    }
    if (!isTauriRuntime()) return profile;
    const saved = await invoke<Profile>("save_profile", { profile });
    setProfiles((prev) => prev.map((p) => (p.id === saved.id ? saved : p)));
    if (activeProfileRef.current.id === saved.id) {
      setActiveProfile(saved);
    }
    return saved;
  }, []);

  const selectProfile = useCallback(
    async (id: string) => {
      await flushPendingSave();
      if (!isTauriRuntime()) {
        const found = profiles.find((p) => p.id === id);
        if (found) setActiveProfile(found);
        return;
      }
      const next = await invoke<Profile>("select_profile", { id });
      activeProfileRef.current = next;
      setActiveProfile(next);
      const nextSettings = { ...settingsRef.current, active_profile_id: next.id };
      settingsRef.current = nextSettings;
      setSettings(nextSettings);
    },
    [flushPendingSave, profiles],
  );

  const createProfile = useCallback(async (name: string) => {
    const trimmed = name.trim() || "Nuevo perfil";
    const draft = createDefaultProfile("", trimmed);
    if (!isTauriRuntime()) {
      draft.id = `profile-${Date.now()}`;
      setProfiles((prev) => [...prev, draft]);
      setActiveProfile(draft);
      return draft;
    }
    const saved = await invoke<Profile>("save_profile", { profile: draft });
    const list = await invoke<Profile[]>("list_profiles");
    setProfiles(list);
    await invoke<Profile>("select_profile", { id: saved.id });
    activeProfileRef.current = saved;
    setActiveProfile(saved);
    const nextSettings = { ...settingsRef.current, active_profile_id: saved.id };
    settingsRef.current = nextSettings;
    setSettings(nextSettings);
    return saved;
  }, []);

  const duplicateProfile = useCallback(async (id: string, newName: string) => {
    if (!isTauriRuntime()) return null;
    const dup = await invoke<Profile>("duplicate_profile", { id, newName });
    const list = await invoke<Profile[]>("list_profiles");
    setProfiles(list);
    await invoke<Profile>("select_profile", { id: dup.id });
    setActiveProfile(dup);
    return dup;
  }, []);

  const deleteProfile = useCallback(async (id: string) => {
    if (!isTauriRuntime()) return;
    const nextActive = await invoke<Profile>("delete_profile", { id });
    const list = await invoke<Profile[]>("list_profiles");
    setProfiles(list);
    setActiveProfile(nextActive);
  }, []);

  const setDefaultProfile = useCallback(async (id: string) => {
    if (!isTauriRuntime()) return;
    await invoke<Profile>("set_default_profile", { id });
    const list = await invoke<Profile[]>("list_profiles");
    setProfiles(list);
    const updatedActive = list.find((p) => p.id === activeProfileRef.current.id);
    if (updatedActive) setActiveProfile(updatedActive);
  }, []);

  const setOutputMode = useCallback(
    async (mode: OutputMode) => {
      await saveProfileNow({ ...activeProfileRef.current, output_mode: mode });
    },
    [saveProfileNow],
  );

  const setLedColor = useCallback(
    async (rgb: [number, number, number], batteryIndicator: boolean) => {
      const immediate = batteryIndicator !== activeProfileRef.current.led_battery_indicator;
      updateActiveProfile(
        (prev) => ({ ...prev, led_rgb: rgb, led_battery_indicator: batteryIndicator }),
        { immediate },
      );
    },
    [updateActiveProfile],
  );

  const testVibration = useCallback(async (left: number, right: number, durationMs = 450) => {
    if (!isTauriRuntime()) return;
    try {
      await invoke("test_vibration", { left, right, durationMs });
    } catch (err) {
      console.error("test_vibration failed:", err);
    }
  }, []);

  const updateSettings = useCallback(async (patch: Partial<AppSettings>) => {
    const merged: AppSettings = { ...settingsRef.current, ...patch };
    settingsRef.current = merged;
    writeCachedTheme(merged.theme);
    writeCachedLang(merged.language);
    setSettings(merged);
    if (!isTauriRuntime()) return merged;

    const reqId = ++settingsReqIdRef.current;
    try {
      const saved = await invoke<AppSettings>("update_settings", { settings: merged });
      if (reqId === settingsReqIdRef.current) {
        settingsRef.current = saved;
        writeCachedTheme(saved.theme);
        writeCachedLang(saved.language);
        setSettings(saved);
      }
      return saved;
    } catch (err) {
      console.error("update_settings failed:", err);
      setError(String(err));
      return merged;
    }
  }, []);

  return {
    profiles,
    activeProfile,
    settings,
    resolvedTheme,
    loading,
    error,
    refreshAll,
    updateActiveProfile,
    saveProfileNow,
    selectProfile,
    createProfile,
    duplicateProfile,
    deleteProfile,
    setDefaultProfile,
    setOutputMode,
    setLedColor,
    testVibration,
    updateSettings,
  };
}
