import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import type {
  DriverFullStatus,
  DriverInstallProgress,
  DriverInstallResponse,
  DriverTarget,
  HidHideStatus,
} from "../types/protocol";

function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export function useDrivers() {
  const [status, setStatus] = useState<DriverFullStatus | null>(null);
  const [checking, setChecking] = useState(false);
  const [busy, setBusy] = useState(false);
  const [installing, setInstalling] = useState(false);
  const [installTarget, setInstallTarget] = useState<DriverTarget | null>(null);
  const [installProgress, setInstallProgress] = useState<DriverInstallProgress | null>(null);
  const [installSuccessMsg, setInstallSuccessMsg] = useState<string | null>(null);
  const [rebootRecommended, setRebootRecommended] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const checkDrivers = useCallback(async () => {
    if (!isTauriRuntime()) return;
    setChecking(true);
    try {
      const res = await invoke<DriverFullStatus>("get_driver_status");
      setStatus(res);
      setError(null);
    } catch (err) {
      console.error("get_driver_status failed:", err);
      setError(String(err));
    } finally {
      setChecking(false);
    }
  }, []);

  useEffect(() => {
    void checkDrivers();
  }, [checkDrivers]);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let cancelled = false;
    let unlisten: (() => void) | null = null;
    listen<DriverInstallProgress>("driver-install-progress", (event) => {
      if (!cancelled) {
        setInstallProgress(event.payload);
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

  const installDrivers = useCallback(async (target: DriverTarget) => {
    if (!isTauriRuntime()) return null;
    setInstalling(true);
    setInstallTarget(target);
    setInstallProgress(null);
    setInstallSuccessMsg(null);
    setRebootRecommended(false);
    setError(null);
    try {
      const res = await invoke<DriverInstallResponse>("install_drivers", { target });
      setStatus(res.status);
      setInstallSuccessMsg(res.result.message);
      setRebootRecommended(res.result.reboot_recommended);
      return res;
    } catch (err) {
      const msg = String(err);
      setError(msg);
      return null;
    } finally {
      setInstalling(false);
      setInstallTarget(null);
      setInstallProgress(null);
    }
  }, []);

  const openExternalUrl = useCallback(async (url: string) => {
    setError(null);
    if (isTauriRuntime()) {
      try {
        await invoke("open_external_url", { url });
        return;
      } catch (rustErr) {
        console.warn("open_external_url failed, falling back to plugin-opener:", rustErr);
        try {
          await openUrl(url);
          return;
        } catch (pluginErr) {
          console.error("openUrl fallback failed:", pluginErr);
          setError(`${String(rustErr)}`);
          return;
        }
      }
    }
    const win = window.open(url, "_blank", "noopener,noreferrer");
    if (!win) {
      setError("No se pudo abrir la URL externa en el navegador.");
    }
  }, []);

  const setCloaking = useCallback(async (enabled: boolean) => {
    if (!isTauriRuntime()) return null;
    setBusy(true);
    setError(null);
    try {
      const hh = await invoke<HidHideStatus>("set_hidhide_cloaking", { enabled });
      setStatus((prev) => (prev ? { ...prev, hidhide: hh } : prev));
      return hh;
    } catch (err) {
      const msg = String(err);
      setError(msg);
      return null;
    } finally {
      setBusy(false);
    }
  }, []);

  const emergencyUnhide = useCallback(async () => {
    if (!isTauriRuntime()) return null;
    setBusy(true);
    setError(null);
    try {
      const hh = await invoke<HidHideStatus>("hidhide_emergency_unhide");
      setStatus((prev) => (prev ? { ...prev, hidhide: hh } : prev));
      return hh;
    } catch (err) {
      const msg = String(err);
      setError(msg);
      return null;
    } finally {
      setBusy(false);
    }
  }, []);

  const dismissInstallMessage = useCallback(() => {
    setInstallSuccessMsg(null);
    setRebootRecommended(false);
    setError(null);
  }, []);

  return {
    status,
    checking,
    busy,
    installing,
    installTarget,
    installProgress,
    installSuccessMsg,
    rebootRecommended,
    error,
    checkDrivers,
    installDrivers,
    openExternalUrl,
    setCloaking,
    emergencyUnhide,
    dismissInstallMessage,
  };
}
