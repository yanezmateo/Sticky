import { useState, type MutableRefObject } from "react";
import {
  Battery,
  BatteryCharging,
  BatteryWarning,
  Compass,
  Cpu,
  Gamepad2,
  ShieldCheck,
  Sparkles,
  Vibrate,
  Wifi,
} from "lucide-react";
import { DriftTestArena } from "../canvas/DriftTestArena";
import { StickVisualizer } from "../canvas/StickVisualizer";
import { DualSenseDiagram } from "../components/DualSenseDiagram";
import { TriggerBar } from "../components/TriggerBar";
import type { TelemetryStatus } from "../hooks/useTelemetry";
import { useI18n } from "../i18n";
import type {
  DriverFullStatus,
  Profile,
  ResolvedTheme,
  StickSide,
  TelemetryFrame,
} from "../types/protocol";

interface DashboardPageProps {
  telemetryRef: MutableRefObject<TelemetryFrame>;
  status: TelemetryStatus;
  profile: Profile;
  drivers: DriverFullStatus | null;
  theme: ResolvedTheme;
  simpleMode?: boolean;
  onToggleDemo: (enabled: boolean) => void;
  onGoToCalibration?: () => void;
}

export function DashboardPage({
  telemetryRef,
  status,
  profile,
  drivers,
  theme,
  simpleMode = false,
  onToggleDemo,
  onGoToCalibration,
}: DashboardPageProps) {
  const { t } = useI18n();
  const [selectedSide, setSelectedSide] = useState<StickSide>("right");
  const [showTrail, setShowTrail] = useState(true);

  const stickCfg = selectedSide === "left" ? profile.left_stick : profile.right_stick;
  const chargeLabel =
    status.charge_status === "charging"
      ? t("dashboard.chargeCharging")
      : status.charge_status === "full"
        ? t("dashboard.chargeFull")
        : status.charge_status === "error"
          ? t("dashboard.chargeError")
          : t("dashboard.chargeDischarging");

  const BatteryIcon =
    status.charge_status === "charging"
      ? BatteryCharging
      : status.charge_status === "error"
        ? BatteryWarning
        : Battery;

  const vigemOk = Boolean(drivers?.drivers.vigembus_installed && drivers?.drivers.vigembus_running);
  const hidhideOk = Boolean(drivers?.drivers.hidhide_installed);
  const hasSignal = status.connected || status.demo_mode;

  return (
    <div className="space-y-5">
      <div className="flex flex-wrap items-end justify-between gap-3">
        <div>
          <h1 className="text-xl font-bold tracking-tight text-slate-900 dark:text-zinc-100">
            {t("dashboard.title")}
          </h1>
          <p className="text-xs text-slate-500 dark:text-zinc-400">
            {t("dashboard.subtitle")}
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <div className="flex items-center gap-1 rounded-xl border border-slate-200 bg-white p-1 text-xs dark:border-zinc-800 dark:bg-zinc-900">
            <button
              type="button"
              onClick={() => setSelectedSide("left")}
              className={`cursor-pointer rounded-lg px-2.5 py-1 font-medium transition-colors ${
                selectedSide === "left"
                  ? "bg-cyan-500/15 text-cyan-700 dark:text-cyan-300"
                  : "text-slate-600 hover:text-slate-900 dark:text-zinc-400 dark:hover:text-zinc-200"
              }`}
            >
              {t("stick.left")}
            </button>
            <button
              type="button"
              onClick={() => setSelectedSide("right")}
              className={`cursor-pointer rounded-lg px-2.5 py-1 font-medium transition-colors ${
                selectedSide === "right"
                  ? "bg-cyan-500/15 text-cyan-700 dark:text-cyan-300"
                  : "text-slate-600 hover:text-slate-900 dark:text-zinc-400 dark:hover:text-zinc-200"
              }`}
            >
              {t("stick.right")}
            </button>
          </div>

          <button
            type="button"
            onClick={() => setShowTrail((v) => !v)}
            className={`cursor-pointer rounded-xl border px-3 py-1.5 text-xs font-medium transition-all ${
              showTrail
                ? "border-cyan-500/35 bg-cyan-500/10 text-cyan-700 dark:text-cyan-300"
                : "border-slate-200 bg-white text-slate-600 dark:border-zinc-800 dark:bg-zinc-900 dark:text-zinc-400"
            }`}
          >
            {t("stick.trail")}
          </button>
        </div>
      </div>

      {!hasSignal && (
        <div className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-dashed border-cyan-500/40 bg-cyan-500/5 px-4 py-3 text-xs text-slate-700 dark:text-zinc-300">
          <div className="flex items-center gap-2.5">
            <Sparkles className="h-4 w-4 shrink-0 text-cyan-600 dark:text-cyan-400" />
            <span>{t("dashboard.noControllerHint")}</span>
          </div>
          <button
            type="button"
            onClick={() => onToggleDemo(true)}
            className="cursor-pointer rounded-xl bg-cyan-600 px-3 py-1.5 font-semibold text-white transition-colors hover:bg-cyan-500 active:scale-[0.98] dark:bg-cyan-500 dark:text-zinc-950"
          >
            {t("topbar.tryDemo")}
          </button>
        </div>
      )}

      {/* Dual Stick Visualizers */}
      <div data-tour="dashboard-visualizers" className="grid grid-cols-1 gap-4 lg:grid-cols-2">
        <StickVisualizer
          telemetryRef={telemetryRef}
          side={selectedSide}
          mode="raw"
          config={stickCfg}
          theme={theme}
          showTrail={showTrail}
          title={selectedSide === "left" ? t("stick.left") : t("stick.right")}
          subtitle={t("dashboard.rawDesc")}
          size={240}
        />
        <StickVisualizer
          telemetryRef={telemetryRef}
          side={selectedSide}
          mode="corrected"
          config={stickCfg}
          theme={theme}
          showTrail={showTrail}
          title={selectedSide === "left" ? t("stick.left") : t("stick.right")}
          subtitle={t("dashboard.correctedDesc")}
          size={240}
        />
      </div>

      {simpleMode ? (
        <div className="space-y-4">
          <div className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-cyan-500/30 bg-cyan-500/8 p-4">
            <div className="flex items-start gap-3">
              <div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-cyan-500/15 text-cyan-700 dark:text-cyan-300">
                <Compass className="h-5 w-5" />
              </div>
              <div>
                <div className="text-sm font-semibold text-slate-900 dark:text-zinc-100">
                  {t("cal.title")}
                </div>
                <p className="text-xs text-slate-600 dark:text-zinc-300">
                  {t("dashboard.simpleCalDesc")}
                </p>
              </div>
            </div>
            {onGoToCalibration && (
              <button
                type="button"
                onClick={onGoToCalibration}
                className="cursor-pointer rounded-xl bg-cyan-600 px-4 py-2 text-xs font-semibold text-white transition-colors hover:bg-cyan-500 active:scale-[0.98] dark:bg-cyan-500 dark:text-zinc-950"
              >
                {t("dashboard.goToCalibration")}
              </button>
            )}
          </div>

          <div className="flex flex-wrap items-center gap-2 rounded-2xl border border-slate-200 bg-white p-3.5 text-xs shadow-sm dark:border-zinc-800 dark:bg-zinc-900/90">
            <span
              className={`inline-flex items-center gap-1.5 rounded-full border px-2.5 py-1 font-medium ${
                vigemOk
                  ? "border-emerald-500/30 bg-emerald-500/10 text-emerald-700 dark:text-emerald-400"
                  : "border-amber-500/30 bg-amber-500/10 text-amber-700 dark:text-amber-300"
              }`}
            >
              <ShieldCheck className="h-3.5 w-3.5" />
              ViGEmBus: {vigemOk ? t("drivers.ok") : t("drivers.missing")}
            </span>
            <span
              className={`inline-flex items-center gap-1.5 rounded-full border px-2.5 py-1 font-medium ${
                hidhideOk
                  ? "border-cyan-500/30 bg-cyan-500/10 text-cyan-700 dark:text-cyan-400"
                  : "border-slate-300 bg-slate-100 text-slate-600 dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-400"
              }`}
            >
              HidHide:{" "}
              {drivers?.hidhide.cloaking_active
                ? t("hidhide.active")
                : hidhideOk
                  ? t("drivers.ok")
                  : t("drivers.missing")}
            </span>
          </div>
        </div>
      ) : (
        <>
          {/* Live Diagram + Triggers & Status */}
          <div className="grid grid-cols-1 gap-4 xl:grid-cols-12">
            <div className="xl:col-span-7">
              <DualSenseDiagram
                telemetryRef={telemetryRef}
                theme={theme}
                ledRgb={profile.led_rgb}
              />
            </div>

            <div className="flex flex-col gap-4 xl:col-span-5">
              {/* Quick stats */}
              <div className="grid grid-cols-2 gap-3">
                <div className="rounded-2xl border border-slate-200 bg-white p-3.5 shadow-sm dark:border-zinc-800 dark:bg-zinc-900/90">
                  <div className="flex items-center gap-1.5 text-[11px] font-medium text-slate-500 dark:text-zinc-400">
                    <Wifi className="h-3.5 w-3.5 text-cyan-600 dark:text-cyan-400" />
                    {t("dashboard.statConnection")}
                  </div>
                  <div className="mt-1.5 text-sm font-semibold text-slate-900 dark:text-zinc-100">
                    {status.demo_mode
                      ? t("topbar.demo")
                      : status.connected
                        ? `${status.transport === "usb" ? t("topbar.usb") : t("topbar.bt")}${status.is_edge ? " · Edge" : ""}`
                        : t("topbar.disconnected")}
                  </div>
                </div>

                <div className="rounded-2xl border border-slate-200 bg-white p-3.5 shadow-sm dark:border-zinc-800 dark:bg-zinc-900/90">
                  <div className="flex items-center gap-1.5 text-[11px] font-medium text-slate-500 dark:text-zinc-400">
                    <BatteryIcon className="h-3.5 w-3.5 text-emerald-600 dark:text-emerald-400" />
                    {t("dashboard.statBattery")}
                  </div>
                  <div className="mt-1.5 flex items-baseline gap-1.5">
                    <span className="font-mono text-sm font-semibold text-slate-900 dark:text-zinc-100">
                      {hasSignal ? `${status.battery_percent}%` : "—"}
                    </span>
                    {hasSignal && (
                      <span className="text-[11px] text-slate-500 dark:text-zinc-400">
                        {chargeLabel}
                      </span>
                    )}
                  </div>
                </div>

                <div className="rounded-2xl border border-slate-200 bg-white p-3.5 shadow-sm dark:border-zinc-800 dark:bg-zinc-900/90">
                  <div className="flex items-center gap-1.5 text-[11px] font-medium text-slate-500 dark:text-zinc-400">
                    <Cpu className="h-3.5 w-3.5 text-sky-600 dark:text-sky-400" />
                    {t("dashboard.statPolling")}
                  </div>
                  <div className="mt-1.5 font-mono text-sm font-semibold text-slate-900 dark:text-zinc-100">
                    {hasSignal ? `${status.polling_hz} Hz` : "0 Hz"}
                  </div>
                </div>

                <div className="rounded-2xl border border-slate-200 bg-white p-3.5 shadow-sm dark:border-zinc-800 dark:bg-zinc-900/90">
                  <div className="flex items-center gap-1.5 text-[11px] font-medium text-slate-500 dark:text-zinc-400">
                    <Gamepad2 className="h-3.5 w-3.5 text-indigo-600 dark:text-indigo-400" />
                    {t("dashboard.statOutput")}
                  </div>
                  <div className="mt-1.5 text-sm font-semibold text-slate-900 dark:text-zinc-100">
                    {profile.output_mode === "Xbox360" ? "Xbox 360" : "DualShock 4"}
                  </div>
                </div>
              </div>

              {/* Driver badges + rumble */}
              <div className="rounded-2xl border border-slate-200 bg-white p-3.5 shadow-sm dark:border-zinc-800 dark:bg-zinc-900/90">
                <div className="flex flex-wrap items-center gap-2 text-xs">
                  <span
                    className={`inline-flex items-center gap-1.5 rounded-full border px-2.5 py-1 font-medium ${
                      vigemOk
                        ? "border-emerald-500/30 bg-emerald-500/10 text-emerald-700 dark:text-emerald-400"
                        : "border-amber-500/30 bg-amber-500/10 text-amber-700 dark:text-amber-300"
                    }`}
                  >
                    <ShieldCheck className="h-3.5 w-3.5" />
                    ViGEmBus: {vigemOk ? t("drivers.ok") : t("drivers.missing")}
                  </span>
                  <span
                    className={`inline-flex items-center gap-1.5 rounded-full border px-2.5 py-1 font-medium ${
                      hidhideOk
                        ? "border-cyan-500/30 bg-cyan-500/10 text-cyan-700 dark:text-cyan-400"
                        : "border-slate-300 bg-slate-100 text-slate-600 dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-400"
                    }`}
                  >
                    HidHide:{" "}
                    {drivers?.hidhide.cloaking_active
                      ? t("hidhide.active")
                      : hidhideOk
                        ? t("drivers.ok")
                        : t("drivers.missing")}
                  </span>
                  <span className="inline-flex items-center gap-1 rounded-full border border-slate-200 bg-slate-50 px-2.5 py-1 font-mono text-[11px] text-slate-600 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-400">
                    <Vibrate className="h-3 w-3" />
                    {status.rumble_left}/{status.rumble_right}
                  </span>
                </div>
              </div>

              {/* Live L2/R2 */}
              <div className="space-y-3 rounded-2xl border border-slate-200 bg-white p-4 shadow-sm dark:border-zinc-800 dark:bg-zinc-900/90">
                <TriggerBar label="L2" which="l2" telemetryRef={telemetryRef} config={profile.l2} compact />
                <TriggerBar label="R2" which="r2" telemetryRef={telemetryRef} config={profile.r2} compact />
              </div>
            </div>
          </div>

          {/* Drift Test Arena */}
          <DriftTestArena
            telemetryRef={telemetryRef}
            theme={theme}
            demoMode={status.demo_mode}
            onToggleDemo={onToggleDemo}
          />
        </>
      )}
    </div>
  );
}
