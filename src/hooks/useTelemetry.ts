import { useCallback, useEffect, useRef, useState } from "react";
import { Channel, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  DEFAULT_TELEMETRY_FRAME,
  type OutputMode,
  type TelemetryFrame,
} from "../types/protocol";

export interface TelemetryStatus {
  connected: boolean;
  demo_mode: boolean;
  is_edge: boolean;
  transport: "usb" | "bluetooth" | "demo" | null;
  battery_percent: number;
  charge_status: "discharging" | "charging" | "full" | "error";
  polling_hz: number;
  correction_enabled: boolean;
  output_mode: OutputMode;
  virtual_pad_active: boolean;
  rumble_left: number;
  rumble_right: number;
  active_error: string | null;
}

const DEFAULT_STATUS: TelemetryStatus = {
  connected: false,
  demo_mode: false,
  is_edge: false,
  transport: null,
  battery_percent: 0,
  charge_status: "discharging",
  polling_hz: 0,
  correction_enabled: true,
  output_mode: "DualShock4",
  virtual_pad_active: false,
  rumble_left: 0,
  rumble_right: 0,
  active_error: null,
};

function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

function statusChanged(a: TelemetryStatus, b: TelemetryFrame, roundedHz: number): boolean {
  return (
    a.connected !== b.connected ||
    a.demo_mode !== b.demo_mode ||
    a.is_edge !== b.is_edge ||
    a.transport !== b.transport ||
    a.battery_percent !== b.battery_percent ||
    a.charge_status !== b.charge_status ||
    a.polling_hz !== roundedHz ||
    a.correction_enabled !== b.correction_enabled ||
    a.output_mode !== b.output_mode ||
    a.virtual_pad_active !== b.virtual_pad_active ||
    a.active_error !== b.active_error ||
    (a.rumble_left > 0) !== (b.rumble_left > 0) ||
    (a.rumble_right > 0) !== (b.rumble_right > 0)
  );
}

export function useTelemetry() {
  const telemetryRef = useRef<TelemetryFrame>({ ...DEFAULT_TELEMETRY_FRAME });
  const lastStatusPushRef = useRef<number>(0);
  const lastStatusRef = useRef<TelemetryStatus>(DEFAULT_STATUS);
  const [status, setStatus] = useState<TelemetryStatus>(DEFAULT_STATUS);

  const applyIncomingFrame = useCallback((frame: TelemetryFrame) => {
    telemetryRef.current = frame;

    const now = performance.now();
    const roundedHz = Math.round(frame.polling_hz);
    const prev = lastStatusRef.current;

    const criticalChanged =
      prev.connected !== frame.connected ||
      prev.demo_mode !== frame.demo_mode ||
      prev.is_edge !== frame.is_edge ||
      prev.transport !== frame.transport ||
      prev.correction_enabled !== frame.correction_enabled ||
      prev.output_mode !== frame.output_mode ||
      prev.virtual_pad_active !== frame.virtual_pad_active ||
      prev.active_error !== frame.active_error ||
      prev.charge_status !== frame.charge_status;

    if (!criticalChanged && now - lastStatusPushRef.current < 250) {
      return;
    }

    if (statusChanged(prev, frame, roundedHz)) {
      const next: TelemetryStatus = {
        connected: frame.connected,
        demo_mode: frame.demo_mode,
        is_edge: frame.is_edge,
        transport: frame.transport,
        battery_percent: frame.battery_percent,
        charge_status: frame.charge_status,
        polling_hz: roundedHz,
        correction_enabled: frame.correction_enabled,
        output_mode: frame.output_mode,
        virtual_pad_active: frame.virtual_pad_active,
        rumble_left: frame.rumble_left,
        rumble_right: frame.rumble_right,
        active_error: frame.active_error,
      };
      lastStatusRef.current = next;
      lastStatusPushRef.current = now;
      setStatus(next);
    }
  }, []);

  useEffect(() => {
    if (!isTauriRuntime()) {
      return;
    }
    let cancelled = false;
    const channel = new Channel<TelemetryFrame>();
    channel.onmessage = (frame) => {
      if (!cancelled) {
        applyIncomingFrame(frame);
      }
    };

    invoke("subscribe_telemetry", { channel }).catch((err) => {
      console.error("Failed to subscribe to telemetry channel:", err);
    });

    return () => {
      cancelled = true;
    };
  }, [applyIncomingFrame]);

  // Listen to correction toggle events emitted from the System Tray menu
  useEffect(() => {
    if (!isTauriRuntime()) {
      return;
    }
    let unlisten: (() => void) | null = null;
    let cancelled = false;

    listen<boolean>("correction-changed", (event) => {
      if (cancelled) return;
      const enabled = event.payload;
      telemetryRef.current = { ...telemetryRef.current, correction_enabled: enabled };
      setStatus((prev) => {
        const next = { ...prev, correction_enabled: enabled };
        lastStatusRef.current = next;
        return next;
      });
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

  const setCorrectionEnabled = useCallback(async (enabled: boolean) => {
    telemetryRef.current = { ...telemetryRef.current, correction_enabled: enabled };
    setStatus((prev) => {
      const next = { ...prev, correction_enabled: enabled };
      lastStatusRef.current = next;
      return next;
    });
    if (isTauriRuntime()) {
      try {
        await invoke("set_correction_enabled", { enabled });
      } catch (err) {
        console.error("set_correction_enabled failed:", err);
      }
    }
  }, []);

  const setDemoMode = useCallback(async (enabled: boolean) => {
    if (!isTauriRuntime()) {
      return;
    }
    try {
      await invoke("set_demo_mode", { enabled });
    } catch (err) {
      console.error("set_demo_mode failed:", err);
    }
  }, []);

  return {
    telemetryRef,
    status,
    isTauri: isTauriRuntime(),
    setCorrectionEnabled,
    setDemoMode,
  };
}
