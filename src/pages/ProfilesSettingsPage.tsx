import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import {
  Copy,
  Download,
  FolderOpen,
  Gamepad2,
  GraduationCap,
  Loader2,
  Palette,
  Plus,
  RefreshCw,
  ShieldAlert,
  Star,
  Trash2,
  Vibrate,
  X,
} from "lucide-react";
import { useI18n, type Lang } from "../i18n";
import type {
  AppSettings,
  DriverFullStatus,
  DriverTarget,
  OutputMode,
  Profile,
  ThemeMode,
  UiMode,
} from "../types/protocol";

interface ProfilesSettingsPageProps {
  profiles: Profile[];
  activeProfile: Profile;
  settings: AppSettings;
  simpleMode?: boolean;
  drivers: DriverFullStatus | null;
  driverBusy: boolean;
  driverInstalling: boolean;
  driverError: string | null;
  onSelectProfile: (id: string) => Promise<void>;
  onCreateProfile: (name: string) => Promise<Profile>;
  onDuplicateProfile: (id: string, newName: string) => Promise<Profile | null>;
  onDeleteProfile: (id: string) => Promise<void>;
  onSetDefaultProfile: (id: string) => Promise<void>;
  onUpdateProfile: (updater: (prev: Profile) => Profile, options?: { immediate?: boolean }) => void;
  onSetOutputMode: (mode: OutputMode) => Promise<void>;
  onSetLedColor: (rgb: [number, number, number], batteryIndicator: boolean) => Promise<void>;
  onTestVibration: (left: number, right: number, durationMs?: number) => Promise<void>;
  onUpdateSettings: (patch: Partial<AppSettings>) => Promise<AppSettings>;
  onSetCloaking: (enabled: boolean) => Promise<unknown>;
  onEmergencyUnhide: () => Promise<unknown>;
  onInstallDrivers: (target: DriverTarget) => Promise<unknown>;
  onCheckDrivers: () => Promise<void>;
  onRestartTutorial: () => void;
}

const LED_SWATCHES: [number, number, number][] = [
  [0, 120, 255],
  [34, 211, 238],
  [16, 185, 129],
  [244, 63, 94],
  [245, 158, 11],
  [139, 92, 246],
];

function rgbToHex([r, g, b]: [number, number, number]): string {
  return `#${[r, g, b].map((v) => v.toString(16).padStart(2, "0")).join("")}`;
}

function hexToRgb(hex: string): [number, number, number] {
  const clean = hex.replace("#", "");
  if (clean.length !== 6) return [0, 120, 255];
  return [
    parseInt(clean.slice(0, 2), 16) || 0,
    parseInt(clean.slice(2, 4), 16) || 0,
    parseInt(clean.slice(4, 6), 16) || 0,
  ];
}

function basenameLower(path: string): string {
  const parts = path.trim().split(/[\\/]/);
  return (parts[parts.length - 1] ?? "").toLowerCase();
}

export function ProfilesSettingsPage({
  profiles,
  activeProfile,
  settings,
  simpleMode = false,
  drivers,
  driverBusy,
  driverInstalling,
  driverError,
  onSelectProfile,
  onCreateProfile,
  onDuplicateProfile,
  onDeleteProfile,
  onSetDefaultProfile,
  onUpdateProfile,
  onSetOutputMode,
  onSetLedColor,
  onTestVibration,
  onUpdateSettings,
  onSetCloaking,
  onEmergencyUnhide,
  onInstallDrivers,
  onCheckDrivers,
  onRestartTutorial,
}: ProfilesSettingsPageProps) {
  const { t, setLang } = useI18n();
  const [newProfileName, setNewProfileName] = useState("");
  const [exeInput, setExeInput] = useState("");
  const [fgExe, setFgExe] = useState<string | null>(null);

  useEffect(() => {
    if (typeof window === "undefined" || !("__TAURI_INTERNALS__" in window)) return;
    const poll = () => {
      invoke<string | null>("get_foreground_exe")
        .then(setFgExe)
        .catch(() => {});
    };
    poll();
    const id = window.setInterval(poll, 1000);
    return () => window.clearInterval(id);
  }, []);

  const addExe = (raw: string) => {
    const clean = basenameLower(raw);
    if (!clean) return;
    onUpdateProfile(
      (prev) => {
        if (prev.linked_exes.includes(clean)) return prev;
        return { ...prev, linked_exes: [...prev.linked_exes, clean] };
      },
      { immediate: true },
    );
    setExeInput("");
  };

  const handlePickExe = async () => {
    try {
      const selected = await openDialog({
        multiple: false,
        filters: [{ name: "Executable", extensions: ["exe"] }],
      });
      if (typeof selected === "string" && selected.length > 0) {
        addExe(selected);
      }
    } catch (err) {
      console.error("dialog open failed:", err);
    }
  };

  return (
    <div className="space-y-5">
      <div>
        <h1 className="text-xl font-bold tracking-tight text-slate-900 dark:text-zinc-100">
          {simpleMode ? t("nav.settingsSimple") : t("profiles.title")}
        </h1>
        <p className="text-xs text-slate-500 dark:text-zinc-400">
          {simpleMode ? t("settings.uiModeDesc") : t("profiles.subtitle")}
        </p>
      </div>

      {!simpleMode && (
        <>
          {/* Profiles CRUD */}
          <div data-tour="profiles-section" className="rounded-2xl border border-slate-200 bg-white p-5 shadow-sm dark:border-zinc-800 dark:bg-zinc-900/90">
        <div className="mb-4 flex flex-wrap items-center justify-between gap-3">
          <h2 className="flex items-center gap-2 text-sm font-semibold text-slate-900 dark:text-zinc-100">
            <Gamepad2 className="h-4 w-4 text-cyan-600 dark:text-cyan-400" />
            {t("profiles.sectionProfiles")}
          </h2>

          <form
            className="flex items-center gap-2"
            onSubmit={async (e) => {
              e.preventDefault();
              await onCreateProfile(newProfileName || `Perfil ${profiles.length + 1}`);
              setNewProfileName("");
            }}
          >
            <input
              type="text"
              placeholder={t("profiles.newProfile")}
              value={newProfileName}
              onChange={(e) => setNewProfileName(e.target.value)}
              className="rounded-xl border border-slate-300 bg-slate-50 px-3 py-1.5 text-xs text-slate-900 outline-none focus:border-cyan-500 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
            />
            <button
              type="submit"
              className="inline-flex cursor-pointer items-center gap-1 rounded-xl bg-cyan-600 px-3 py-1.5 text-xs font-semibold text-white hover:bg-cyan-500 dark:bg-cyan-500 dark:text-zinc-950"
            >
              <Plus className="h-3.5 w-3.5" />
              {t("profiles.newProfile")}
            </button>
          </form>
        </div>

        <div className="grid grid-cols-1 gap-3 md:grid-cols-2 lg:grid-cols-3">
          {profiles.map((p) => {
            const isActive = p.id === activeProfile.id;
            return (
              <div
                key={p.id}
                onClick={() => void onSelectProfile(p.id)}
                className={`cursor-pointer rounded-xl border p-3.5 transition-all ${
                  isActive
                    ? "border-cyan-500 bg-cyan-500/8 shadow-xs"
                    : "border-slate-200 bg-slate-50/70 hover:border-cyan-500/40 dark:border-zinc-800 dark:bg-zinc-950/60"
                }`}
              >
                <div className="flex items-start justify-between gap-2">
                  <div className="min-w-0">
                    <div className="flex items-center gap-1.5">
                      <span
                        className="h-2.5 w-2.5 shrink-0 rounded-full"
                        style={{ backgroundColor: rgbToHex(p.led_rgb) }}
                      />
                      <span className="truncate text-sm font-semibold text-slate-900 dark:text-zinc-100">
                        {p.name}
                      </span>
                    </div>
                    <div className="mt-1 flex flex-wrap gap-1 text-[10px] font-medium">
                      <span className="rounded bg-slate-200 px-1.5 py-0.5 text-slate-700 dark:bg-zinc-800 dark:text-zinc-300">
                        {p.output_mode === "Xbox360" ? "X360" : "DS4"}
                      </span>
                      {p.is_default && (
                        <span className="rounded bg-amber-500/15 px-1.5 py-0.5 text-amber-700 dark:text-amber-300">
                          {t("profiles.defaultBadge")}
                        </span>
                      )}
                      {isActive && (
                        <span className="rounded bg-cyan-500/20 px-1.5 py-0.5 text-cyan-700 dark:text-cyan-300">
                          {t("profiles.activeBadge")}
                        </span>
                      )}
                    </div>
                  </div>

                  <div
                    className="flex items-center gap-1"
                    onClick={(e) => e.stopPropagation()}
                  >
                    {!p.is_default && (
                      <button
                        type="button"
                        title={t("profiles.setDefault")}
                        onClick={() => void onSetDefaultProfile(p.id)}
                        className="cursor-pointer rounded-lg p-1 text-slate-500 hover:bg-amber-500/15 hover:text-amber-600 dark:text-zinc-400"
                      >
                        <Star className="h-3.5 w-3.5" />
                      </button>
                    )}
                    <button
                      type="button"
                      title={t("profiles.duplicate")}
                      onClick={() => void onDuplicateProfile(p.id, `${p.name} (Copia)`)}
                      className="cursor-pointer rounded-lg p-1 text-slate-500 hover:bg-slate-200 dark:text-zinc-400 dark:hover:bg-zinc-800"
                    >
                      <Copy className="h-3.5 w-3.5" />
                    </button>
                    <button
                      type="button"
                      title={t("profiles.delete")}
                      disabled={profiles.length <= 1}
                      onClick={() => void onDeleteProfile(p.id)}
                      className="cursor-pointer rounded-lg p-1 text-rose-500 hover:bg-rose-500/15 disabled:opacity-30"
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                    </button>
                  </div>
                </div>
              </div>
            );
          })}
        </div>

        {/* Active profile rename & output mode */}
        <div className="mt-4 grid grid-cols-1 gap-4 border-t border-slate-200 pt-4 md:grid-cols-2 dark:border-zinc-800">
          <div className="space-y-1">
            <label className="text-xs font-medium text-slate-600 dark:text-zinc-400">
              {t("profiles.rename")}
            </label>
            <input
              type="text"
              value={activeProfile.name}
              onChange={(e) =>
                onUpdateProfile((prev) => ({ ...prev, name: e.target.value }), {
                  immediate: false,
                })
              }
              className="w-full rounded-xl border border-slate-300 bg-slate-50 px-3 py-2 text-sm font-medium text-slate-900 outline-none focus:border-cyan-500 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
            />
          </div>

          <div className="space-y-1">
            <label className="text-xs font-medium text-slate-600 dark:text-zinc-400">
              {t("profiles.outputMode")}
            </label>
            <div className="grid grid-cols-2 gap-1 rounded-xl border border-slate-200 bg-slate-100 p-1 text-xs dark:border-zinc-800 dark:bg-zinc-950">
              <button
                type="button"
                onClick={() => void onSetOutputMode("Xbox360")}
                className={`cursor-pointer rounded-lg py-1.5 font-semibold transition-colors ${
                  activeProfile.output_mode === "Xbox360"
                    ? "bg-white text-cyan-700 shadow-xs dark:bg-zinc-800 dark:text-cyan-400"
                    : "text-slate-600 dark:text-zinc-400"
                }`}
              >
                Xbox 360 (XInput)
              </button>
              <button
                type="button"
                onClick={() => void onSetOutputMode("DualShock4")}
                className={`cursor-pointer rounded-lg py-1.5 font-semibold transition-colors ${
                  activeProfile.output_mode === "DualShock4"
                    ? "bg-white text-cyan-700 shadow-xs dark:bg-zinc-800 dark:text-cyan-400"
                    : "text-slate-600 dark:text-zinc-400"
                }`}
              >
                DualShock 4
              </button>
            </div>
          </div>
        </div>
      </div>

      {/* Auto-switch by .exe */}
      <div className="space-y-3 rounded-2xl border border-slate-200 bg-white p-5 shadow-sm dark:border-zinc-800 dark:bg-zinc-900/90">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h2 className="text-sm font-semibold text-slate-900 dark:text-zinc-100">
              {t("profiles.autoSwitchTitle")}
            </h2>
            <p className="text-xs text-slate-500 dark:text-zinc-400">
              {t("profiles.autoSwitchDesc")}
            </p>
          </div>
          <button
            type="button"
            onClick={() =>
              void onUpdateSettings({ auto_switch_enabled: !settings.auto_switch_enabled })
            }
            className={`relative h-6 w-11 cursor-pointer rounded-full transition-colors ${
              settings.auto_switch_enabled
                ? "bg-cyan-600 dark:bg-cyan-500"
                : "bg-slate-300 dark:bg-zinc-700"
            }`}
          >
            <span
              className={`absolute top-0.5 h-5 w-5 rounded-full bg-white shadow transition-transform ${
                settings.auto_switch_enabled ? "left-[22px]" : "left-0.5"
              }`}
            />
          </button>
        </div>

        <div className="text-xs text-slate-600 dark:text-zinc-400">
          {t("profiles.foregroundExe")}:{" "}
          <span className="rounded bg-slate-100 px-2 py-0.5 font-mono text-slate-900 dark:bg-zinc-950 dark:text-cyan-400">
            {fgExe ?? "—"}
          </span>
        </div>

        <div className="flex flex-wrap gap-2">
          <button
            type="button"
            onClick={() => void handlePickExe()}
            className="inline-flex cursor-pointer items-center gap-1.5 rounded-xl border border-cyan-500/40 bg-cyan-500/10 px-3 py-1.5 text-xs font-semibold text-cyan-700 hover:bg-cyan-500/20 dark:text-cyan-300"
          >
            <FolderOpen className="h-3.5 w-3.5" />
            {t("profiles.pickExe")}
          </button>
          <form
            className="flex flex-1 items-center gap-2"
            onSubmit={(e) => {
              e.preventDefault();
              addExe(exeInput);
            }}
          >
            <input
              type="text"
              placeholder={t("profiles.addExePlaceholder")}
              value={exeInput}
              onChange={(e) => setExeInput(e.target.value)}
              className="flex-1 rounded-xl border border-slate-300 bg-slate-50 px-3 py-1.5 font-mono text-xs text-slate-900 outline-none focus:border-cyan-500 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
            />
            <button
              type="submit"
              className="cursor-pointer rounded-xl border border-slate-300 bg-white px-3 py-1.5 text-xs font-medium hover:bg-slate-50 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-200"
            >
              {t("profiles.addExe")}
            </button>
          </form>
        </div>

        <div className="flex flex-wrap gap-1.5">
          {activeProfile.linked_exes.length === 0 ? (
            <span className="text-xs text-slate-500 dark:text-zinc-500">
              {t("profiles.noLinkedExes")}
            </span>
          ) : (
            activeProfile.linked_exes.map((exe) => (
              <span
                key={exe}
                className="inline-flex items-center gap-1 rounded-full border border-cyan-500/30 bg-cyan-500/10 px-2.5 py-1 font-mono text-xs text-cyan-700 dark:text-cyan-300"
              >
                {exe}
                <button
                  type="button"
                  onClick={() =>
                    onUpdateProfile(
                      (prev) => ({
                        ...prev,
                        linked_exes: prev.linked_exes.filter((e) => e !== exe),
                      }),
                      { immediate: true },
                    )
                  }
                  className="cursor-pointer rounded-full p-0.5 hover:bg-cyan-500/20"
                >
                  <X className="h-3 w-3" />
                </button>
              </span>
            ))
          )}
        </div>
      </div>
        </>
      )}

      {simpleMode && (
        <div className="space-y-2 rounded-2xl border border-slate-200 bg-white p-5 shadow-sm dark:border-zinc-800 dark:bg-zinc-900/90">
          <label className="text-sm font-semibold text-slate-900 dark:text-zinc-100">
            {t("profiles.outputMode")}
          </label>
          <div className="grid grid-cols-2 gap-1 rounded-xl border border-slate-200 bg-slate-100 p-1 text-xs dark:border-zinc-800 dark:bg-zinc-950">
            {(["DualShock4", "Xbox360"] as const).map((mode) => (
              <button
                key={mode}
                type="button"
                onClick={() => void onSetOutputMode(mode)}
                className={`cursor-pointer rounded-lg py-1.5 font-semibold transition-colors ${
                  activeProfile.output_mode === mode
                    ? "bg-white text-cyan-700 shadow-xs dark:bg-zinc-800 dark:text-cyan-400"
                    : "text-slate-600 dark:text-zinc-400"
                }`}
              >
                {mode === "DualShock4" ? "DualShock 4 (PlayStation)" : "Xbox 360 (XInput)"}
              </button>
            ))}
          </div>
        </div>
      )}

      {/* Hardware LED & Rumble + HidHide */}
      <div className={`grid grid-cols-1 gap-4 ${simpleMode ? "" : "lg:grid-cols-2"}`}>
        {!simpleMode && (
        <div className="space-y-4 rounded-2xl border border-slate-200 bg-white p-5 shadow-sm dark:border-zinc-800 dark:bg-zinc-900/90">
          <h2 className="flex items-center gap-2 text-sm font-semibold text-slate-900 dark:text-zinc-100">
            <Palette className="h-4 w-4 text-cyan-600 dark:text-cyan-400" />
            {t("hw.title")}
          </h2>

          <div className="flex flex-wrap items-center gap-2.5">
            <input
              type="color"
              value={rgbToHex(activeProfile.led_rgb)}
              onChange={(e) =>
                void onSetLedColor(hexToRgb(e.target.value), activeProfile.led_battery_indicator)
              }
              className="h-9 w-12 cursor-pointer rounded-lg border border-slate-300 bg-transparent dark:border-zinc-700"
            />
            {LED_SWATCHES.map((rgb) => (
              <button
                key={rgb.join(",")}
                type="button"
                onClick={() => void onSetLedColor(rgb, activeProfile.led_battery_indicator)}
                className="h-7 w-7 cursor-pointer rounded-full border border-white/50 shadow-xs transition-transform hover:scale-110 active:scale-95"
                style={{ backgroundColor: rgbToHex(rgb) }}
              />
            ))}
          </div>

          <div className="grid grid-cols-3 gap-2">
            {(["R", "G", "B"] as const).map((ch, idx) => (
              <div key={ch} className="space-y-1">
                <div className="flex justify-between font-mono text-[11px] text-slate-600 dark:text-zinc-400">
                  <span>{ch}</span>
                  <span>{activeProfile.led_rgb[idx]}</span>
                </div>
                <input
                  type="range"
                  min={0}
                  max={255}
                  value={activeProfile.led_rgb[idx]}
                  onChange={(e) => {
                    const next: [number, number, number] = [...activeProfile.led_rgb];
                    next[idx] = parseInt(e.target.value, 10);
                    void onSetLedColor(next, activeProfile.led_battery_indicator);
                  }}
                  className="w-full"
                />
              </div>
            ))}
          </div>

          <div className="flex items-center justify-between border-t border-slate-200 pt-3 dark:border-zinc-800">
            <div>
              <div className="text-xs font-medium text-slate-800 dark:text-zinc-200">
                {t("hw.ledBattery")}
              </div>
              <div className="text-[11px] text-slate-500 dark:text-zinc-400">
                {t("hw.ledBatteryDesc")}
              </div>
            </div>
            <button
              type="button"
              onClick={() =>
                void onSetLedColor(activeProfile.led_rgb, !activeProfile.led_battery_indicator)
              }
              className={`relative h-6 w-11 cursor-pointer rounded-full transition-colors ${
                activeProfile.led_battery_indicator
                  ? "bg-cyan-600 dark:bg-cyan-500"
                  : "bg-slate-300 dark:bg-zinc-700"
              }`}
            >
              <span
                className={`absolute top-0.5 h-5 w-5 rounded-full bg-white shadow transition-transform ${
                  activeProfile.led_battery_indicator ? "left-[22px]" : "left-0.5"
                }`}
              />
            </button>
          </div>

          <div className="flex flex-wrap gap-2 pt-1">
            <button
              type="button"
              onClick={() => void onTestVibration(60, 180, 350)}
              className="inline-flex cursor-pointer items-center gap-1.5 rounded-xl border border-slate-300 bg-slate-50 px-3 py-1.5 text-xs font-medium text-slate-700 hover:border-cyan-500/40 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-200"
            >
              <Vibrate className="h-3.5 w-3.5" />
              {t("hw.testRumbleSoft")}
            </button>
            <button
              type="button"
              onClick={() => void onTestVibration(255, 220, 500)}
              className="inline-flex cursor-pointer items-center gap-1.5 rounded-xl border border-cyan-500/40 bg-cyan-500/10 px-3 py-1.5 text-xs font-semibold text-cyan-700 hover:bg-cyan-500/20 dark:text-cyan-300"
            >
              <Vibrate className="h-3.5 w-3.5" />
              {t("hw.testRumbleStrong")}
            </button>
          </div>
        </div>
        )}

        {/* Drivers & HidHide */}
        <div data-tour="drivers-section" className="space-y-4 rounded-2xl border border-slate-200 bg-white p-5 shadow-sm dark:border-zinc-800 dark:bg-zinc-900/90">
          <div className="flex items-center justify-between gap-2">
            <h2 className="flex items-center gap-2 text-sm font-semibold text-slate-900 dark:text-zinc-100">
              <ShieldAlert className="h-4 w-4 text-rose-500" />
              {t("hidhide.title")}
            </h2>
            <button
              type="button"
              onClick={() => void onCheckDrivers()}
              className="inline-flex cursor-pointer items-center gap-1 rounded-lg border border-slate-300 px-2.5 py-1 text-[11px] font-medium hover:bg-slate-100 dark:border-zinc-700 dark:hover:bg-zinc-800"
            >
              <RefreshCw className="h-3 w-3" />
              {t("drivers.recheck")}
            </button>
          </div>

          <div className="flex flex-wrap items-center gap-2 text-[11px]">
            <span
              className={`rounded-full border px-2.5 py-0.5 font-medium ${
                drivers?.drivers.vigembus_installed && drivers?.drivers.vigembus_running
                  ? "border-emerald-500/35 bg-emerald-500/10 text-emerald-700 dark:text-emerald-300"
                  : "border-amber-500/35 bg-amber-500/10 text-amber-700 dark:text-amber-300"
              }`}
            >
              {t("drivers.vigemLabel")}:{" "}
              {drivers?.drivers.vigembus_installed
                ? drivers.drivers.vigembus_running
                  ? t("drivers.ok")
                  : t("drivers.stopped")
                : t("drivers.missing")}
            </span>
            <span
              className={`rounded-full border px-2.5 py-0.5 font-medium ${
                drivers?.drivers.hidhide_installed
                  ? "border-emerald-500/35 bg-emerald-500/10 text-emerald-700 dark:text-emerald-300"
                  : "border-cyan-500/35 bg-cyan-500/10 text-cyan-700 dark:text-cyan-300"
              }`}
            >
              {t("drivers.hidhideLabel")}:{" "}
              {drivers?.drivers.hidhide_installed ? t("drivers.ok") : t("drivers.missing")}
            </span>
            {(!drivers?.drivers.vigembus_installed ||
              !drivers?.drivers.vigembus_running ||
              !drivers?.drivers.hidhide_installed) && (
              <button
                type="button"
                disabled={driverInstalling}
                onClick={() => void onInstallDrivers("all")}
                className="inline-flex cursor-pointer items-center gap-1 rounded-full bg-cyan-600 px-3 py-1 font-semibold text-white transition-colors hover:bg-cyan-500 disabled:opacity-50 dark:bg-cyan-500 dark:text-zinc-950"
              >
                {driverInstalling ? (
                  <Loader2 className="h-3 w-3 animate-spin" />
                ) : (
                  <Download className="h-3 w-3" />
                )}
                {driverInstalling ? t("drivers.installing") : t("drivers.installAuto")}
              </button>
            )}
          </div>

          <div className="flex items-center justify-between gap-3 rounded-xl bg-slate-50 p-3 dark:bg-zinc-950/70">
            <div>
              <div className="text-xs font-semibold text-slate-800 dark:text-zinc-200">
                {t("hidhide.cloakToggle")}
              </div>
              <div className="text-[11px] text-slate-500 dark:text-zinc-400">
                {t("hidhide.cloakDesc")}
              </div>
            </div>
            <button
              type="button"
              disabled={driverBusy || !drivers?.drivers.hidhide_installed}
              onClick={() => void onSetCloaking(!drivers?.hidhide.cloaking_active)}
              className={`relative h-6 w-11 shrink-0 cursor-pointer rounded-full transition-colors disabled:opacity-40 ${
                drivers?.hidhide.cloaking_active
                  ? "bg-cyan-600 dark:bg-cyan-500"
                  : "bg-slate-300 dark:bg-zinc-700"
              }`}
            >
              <span
                className={`absolute top-0.5 h-5 w-5 rounded-full bg-white shadow transition-transform ${
                  drivers?.hidhide.cloaking_active ? "left-[22px]" : "left-0.5"
                }`}
              />
            </button>
          </div>

          <p className="text-[11px] leading-relaxed text-slate-500 dark:text-zinc-400">
            {drivers?.hidhide.warning ?? t("hidhide.alreadyOpen")}
          </p>

          {(driverError || drivers?.hidhide.last_error) && (
            <div className="rounded-xl border border-rose-500/30 bg-rose-500/10 p-2.5 text-xs text-rose-700 dark:text-rose-300">
              {driverError ?? drivers?.hidhide.last_error}
            </div>
          )}

          <button
            type="button"
            disabled={driverBusy}
            onClick={() => void onEmergencyUnhide()}
            className="flex w-full cursor-pointer items-center justify-center gap-2 rounded-xl border border-rose-500/40 bg-rose-600 px-4 py-2.5 text-xs font-semibold text-white transition-colors hover:bg-rose-500 active:scale-[0.98] disabled:opacity-50"
          >
            <ShieldAlert className="h-4 w-4" />
            {t("hidhide.emergencyBtn")}
          </button>
        </div>
      </div>

      {/* App Preferences */}
      <div className="space-y-4 rounded-2xl border border-slate-200 bg-white p-5 shadow-sm dark:border-zinc-800 dark:bg-zinc-900/90">
        <h2 className="text-sm font-semibold text-slate-900 dark:text-zinc-100">
          {t("settings.title")}
        </h2>

        <div
          data-tour="ui-mode-section"
          className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-slate-200 bg-slate-50 p-3.5 dark:border-zinc-800 dark:bg-zinc-950/60"
        >
          <div>
            <div className="text-xs font-semibold text-slate-900 dark:text-zinc-100">
              {t("settings.uiModeTitle")}
            </div>
            <div className="text-[11px] text-slate-500 dark:text-zinc-400">
              {t("settings.uiModeDesc")}
            </div>
          </div>
          <div className="grid shrink-0 grid-cols-2 gap-1 rounded-xl border border-slate-200 bg-slate-100 p-1 text-xs dark:border-zinc-800 dark:bg-zinc-900">
            {(["simple", "advanced"] as UiMode[]).map((m) => (
              <button
                key={m}
                type="button"
                onClick={() => void onUpdateSettings({ ui_mode: m })}
                className={`cursor-pointer rounded-lg px-3 py-1.5 font-semibold transition-colors ${
                  settings.ui_mode === m
                    ? "bg-white text-cyan-700 shadow-xs dark:bg-zinc-800 dark:text-cyan-400"
                    : "text-slate-600 dark:text-zinc-400"
                }`}
              >
                {m === "simple" ? t("settings.uiModeSimple") : t("settings.uiModeAdvanced")}
              </button>
            ))}
          </div>
        </div>

        <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
          <div className="space-y-1.5">
            <div className="text-xs font-medium text-slate-600 dark:text-zinc-400">
              {t("settings.theme")}
            </div>
            <div className="grid grid-cols-3 gap-1 rounded-xl border border-slate-200 bg-slate-100 p-1 text-xs dark:border-zinc-800 dark:bg-zinc-950">
              {(["dark", "light", "system"] as ThemeMode[]).map((m) => (
                <button
                  key={m}
                  type="button"
                  onClick={() => void onUpdateSettings({ theme: m })}
                  className={`cursor-pointer rounded-lg py-1.5 font-medium transition-colors ${
                    settings.theme === m
                      ? "bg-white text-cyan-700 shadow-xs dark:bg-zinc-800 dark:text-cyan-400"
                      : "text-slate-600 dark:text-zinc-400"
                  }`}
                >
                  {m === "dark"
                    ? t("settings.themeDark")
                    : m === "light"
                      ? t("settings.themeLight")
                      : t("settings.themeSystem")}
                </button>
              ))}
            </div>
          </div>

          <div className="space-y-1.5">
            <div className="text-xs font-medium text-slate-600 dark:text-zinc-400">
              {t("settings.language")}
            </div>
            <div className="grid grid-cols-2 gap-1 rounded-xl border border-slate-200 bg-slate-100 p-1 text-xs dark:border-zinc-800 dark:bg-zinc-950">
              {(["es", "en"] as Lang[]).map((lng) => (
                <button
                  key={lng}
                  type="button"
                  onClick={() => {
                    setLang(lng);
                    void onUpdateSettings({ language: lng });
                  }}
                  className={`cursor-pointer rounded-lg py-1.5 font-medium transition-colors ${
                    settings.language === lng
                      ? "bg-white text-cyan-700 shadow-xs dark:bg-zinc-800 dark:text-cyan-400"
                      : "text-slate-600 dark:text-zinc-400"
                  }`}
                >
                  {lng === "es" ? "Español" : "English"}
                </button>
              ))}
            </div>
          </div>
        </div>

        <div className="grid grid-cols-1 gap-3 border-t border-slate-200 pt-3 md:grid-cols-2 dark:border-zinc-800">
          <div className="flex items-center justify-between gap-3 rounded-xl bg-slate-50 p-3 dark:bg-zinc-950/60">
            <div>
              <div className="text-xs font-medium text-slate-800 dark:text-zinc-200">
                {t("settings.startWithWindows")}
              </div>
              <div className="text-[11px] text-slate-500 dark:text-zinc-400">
                {t("settings.startWithWindowsDesc")}
              </div>
            </div>
            <button
              type="button"
              onClick={() =>
                void onUpdateSettings({ start_with_windows: !settings.start_with_windows })
              }
              className={`relative h-6 w-11 shrink-0 cursor-pointer rounded-full transition-colors ${
                settings.start_with_windows
                  ? "bg-cyan-600 dark:bg-cyan-500"
                  : "bg-slate-300 dark:bg-zinc-700"
              }`}
            >
              <span
                className={`absolute top-0.5 h-5 w-5 rounded-full bg-white shadow transition-transform ${
                  settings.start_with_windows ? "left-[22px]" : "left-0.5"
                }`}
              />
            </button>
          </div>

          <div className="flex items-center justify-between gap-3 rounded-xl bg-slate-50 p-3 dark:bg-zinc-950/60">
            <div>
              <div className="text-xs font-medium text-slate-800 dark:text-zinc-200">
                {t("settings.minimizeToTray")}
              </div>
              <div className="text-[11px] text-slate-500 dark:text-zinc-400">
                {t("settings.minimizeToTrayDesc")}
              </div>
            </div>
            <button
              type="button"
              onClick={() =>
                void onUpdateSettings({
                  minimize_to_tray_on_close: !settings.minimize_to_tray_on_close,
                })
              }
              className={`relative h-6 w-11 shrink-0 cursor-pointer rounded-full transition-colors ${
                settings.minimize_to_tray_on_close
                  ? "bg-cyan-600 dark:bg-cyan-500"
                  : "bg-slate-300 dark:bg-zinc-700"
              }`}
            >
              <span
                className={`absolute top-0.5 h-5 w-5 rounded-full bg-white shadow transition-transform ${
                  settings.minimize_to_tray_on_close ? "left-[22px]" : "left-0.5"
                }`}
              />
            </button>
          </div>
        </div>

        <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-cyan-500/25 bg-cyan-500/6 p-3.5">
          <div className="flex items-start gap-2.5">
            <GraduationCap className="mt-0.5 h-4 w-4 shrink-0 text-cyan-600 dark:text-cyan-400" />
            <div>
              <div className="text-xs font-semibold text-slate-900 dark:text-zinc-100">
                {t("settings.tutorialTitle")}
              </div>
              <div className="text-[11px] text-slate-500 dark:text-zinc-400">
                {t("settings.tutorialDesc")}
              </div>
            </div>
          </div>
          <button
            type="button"
            data-tour="restart-tutorial-btn"
            onClick={onRestartTutorial}
            className="inline-flex cursor-pointer items-center gap-1.5 rounded-xl bg-cyan-600 px-3.5 py-2 text-xs font-semibold text-white transition-colors hover:bg-cyan-500 active:scale-[0.98] dark:bg-cyan-500 dark:text-zinc-950"
          >
            <GraduationCap className="h-3.5 w-3.5" />
            {t("settings.restartTutorial")}
          </button>
        </div>
      </div>
    </div>
  );
}
