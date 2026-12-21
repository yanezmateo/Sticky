import { useState, type MutableRefObject } from "react";
import { ChevronDown, ChevronUp, RotateCcw } from "lucide-react";
import { CurveEditor } from "../canvas/CurveEditor";
import { StickVisualizer } from "../canvas/StickVisualizer";
import { TriggerBar } from "../components/TriggerBar";
import { useI18n } from "../i18n";
import {
  DEFAULT_STICK_CONFIG,
  type Profile,
  type ResolvedTheme,
  type StickConfig,
  type StickSide,
  type TelemetryFrame,
  type TriggerConfig,
} from "../types/protocol";

interface SticksTriggersPageProps {
  telemetryRef: MutableRefObject<TelemetryFrame>;
  profile: Profile;
  theme: ResolvedTheme;
  onUpdateProfile: (updater: (prev: Profile) => Profile, options?: { immediate?: boolean }) => void;
}

function SliderRow({
  label,
  value,
  min,
  max,
  step,
  format,
  onChange,
}: {
  label: string;
  value: number;
  min: number;
  max: number;
  step: number;
  format: (v: number) => string;
  onChange: (v: number) => void;
}) {
  return (
    <div className="space-y-1">
      <div className="flex items-center justify-between text-xs">
        <span className="text-slate-600 dark:text-zinc-300">{label}</span>
        <span className="font-mono font-semibold text-slate-900 dark:text-zinc-100">
          {format(value)}
        </span>
      </div>
      <input
        type="range"
        min={min}
        max={max}
        step={step}
        value={value}
        onChange={(e) => onChange(parseFloat(e.target.value))}
        className="w-full"
      />
    </div>
  );
}

export function SticksTriggersPage({
  telemetryRef,
  profile,
  theme,
  onUpdateProfile,
}: SticksTriggersPageProps) {
  const { t } = useI18n();
  const [side, setSide] = useState<StickSide>("right");
  const [showLimits, setShowLimits] = useState(false);

  const stick = side === "left" ? profile.left_stick : profile.right_stick;

  const updateStick = (patch: Partial<StickConfig>, immediate = false) => {
    onUpdateProfile(
      (prev) =>
        side === "left"
          ? { ...prev, left_stick: { ...prev.left_stick, ...patch } }
          : { ...prev, right_stick: { ...prev.right_stick, ...patch } },
      { immediate },
    );
  };

  const updateTrigger = (which: "l2" | "r2", patch: Partial<TriggerConfig>, immediate = false) => {
    onUpdateProfile(
      (prev) => ({
        ...prev,
        [which]: { ...prev[which], ...patch },
      }),
      { immediate },
    );
  };

  return (
    <div className="space-y-5">
      <div className="flex flex-wrap items-end justify-between gap-3">
        <div>
          <h1 className="text-xl font-bold tracking-tight text-slate-900 dark:text-zinc-100">
            {t("sticks.title")}
          </h1>
          <p className="text-xs text-slate-500 dark:text-zinc-400">{t("sticks.subtitle")}</p>
        </div>

        <div className="flex items-center gap-2">
          <div className="flex items-center gap-1 rounded-xl border border-slate-200 bg-white p-1 text-xs dark:border-zinc-800 dark:bg-zinc-900">
            <button
              type="button"
              onClick={() => setSide("left")}
              className={`cursor-pointer rounded-lg px-3 py-1.5 font-medium transition-colors ${
                side === "left"
                  ? "bg-cyan-500/15 text-cyan-700 dark:text-cyan-300"
                  : "text-slate-600 dark:text-zinc-400"
              }`}
            >
              {t("stick.left")}
            </button>
            <button
              type="button"
              onClick={() => setSide("right")}
              className={`cursor-pointer rounded-lg px-3 py-1.5 font-medium transition-colors ${
                side === "right"
                  ? "bg-cyan-500/15 text-cyan-700 dark:text-cyan-300"
                  : "text-slate-600 dark:text-zinc-400"
              }`}
            >
              {t("stick.right")}
            </button>
          </div>
          <button
            type="button"
            onClick={() => updateStick({ ...DEFAULT_STICK_CONFIG }, true)}
            className="inline-flex cursor-pointer items-center gap-1.5 rounded-xl border border-slate-200 bg-white px-3 py-2 text-xs font-medium text-slate-700 hover:bg-slate-50 dark:border-zinc-800 dark:bg-zinc-900 dark:text-zinc-300"
          >
            <RotateCcw className="h-3.5 w-3.5" />
            {t("sticks.resetStick")}
          </button>
        </div>
      </div>

      {/* Main Stick Grid */}
      <div data-tour="sticks-controls" className="grid grid-cols-1 gap-4 xl:grid-cols-12">
        {/* Overlay visualizer + offset */}
        <div className="space-y-4 xl:col-span-5">
          <StickVisualizer
            telemetryRef={telemetryRef}
            side={side}
            mode="overlay"
            config={stick}
            theme={theme}
            title={side === "left" ? t("stick.left") : t("stick.right")}
            subtitle={t("stick.overlay")}
            size={240}
          />

          <div className="space-y-3 rounded-2xl border border-slate-200 bg-white p-4 shadow-sm dark:border-zinc-800 dark:bg-zinc-900/90">
            <h3 className="text-sm font-semibold text-slate-900 dark:text-zinc-100">
              {t("sticks.centerOffset")}
            </h3>
            <SliderRow
              label={t("sticks.centerX")}
              value={stick.center_x}
              min={-0.35}
              max={0.35}
              step={0.005}
              format={(v) => (v >= 0 ? `+${v.toFixed(3)}` : v.toFixed(3))}
              onChange={(v) => updateStick({ center_x: v })}
            />
            <SliderRow
              label={t("sticks.centerY")}
              value={stick.center_y}
              min={-0.35}
              max={0.35}
              step={0.005}
              format={(v) => (v >= 0 ? `+${v.toFixed(3)}` : v.toFixed(3))}
              onChange={(v) => updateStick({ center_y: v })}
            />

            <button
              type="button"
              onClick={() => setShowLimits((v) => !v)}
              className="flex w-full cursor-pointer items-center justify-between border-t border-slate-200 pt-2.5 text-xs font-medium text-slate-600 dark:border-zinc-800 dark:text-zinc-400"
            >
              <span>{t("sticks.limitsAdvanced")}</span>
              {showLimits ? <ChevronUp className="h-4 w-4" /> : <ChevronDown className="h-4 w-4" />}
            </button>
            {showLimits && (
              <div className="grid grid-cols-2 gap-3 pt-1">
                <SliderRow
                  label="Min X"
                  value={stick.min_x}
                  min={-1}
                  max={-0.5}
                  step={0.01}
                  format={(v) => v.toFixed(2)}
                  onChange={(v) => updateStick({ min_x: v })}
                />
                <SliderRow
                  label="Max X"
                  value={stick.max_x}
                  min={0.5}
                  max={1}
                  step={0.01}
                  format={(v) => v.toFixed(2)}
                  onChange={(v) => updateStick({ max_x: v })}
                />
                <SliderRow
                  label="Min Y"
                  value={stick.min_y}
                  min={-1}
                  max={-0.5}
                  step={0.01}
                  format={(v) => v.toFixed(2)}
                  onChange={(v) => updateStick({ min_y: v })}
                />
                <SliderRow
                  label="Max Y"
                  value={stick.max_y}
                  min={0.5}
                  max={1}
                  step={0.01}
                  format={(v) => v.toFixed(2)}
                  onChange={(v) => updateStick({ max_y: v })}
                />
              </div>
            )}
          </div>
        </div>

        {/* Deadzone + Jitter + Curve */}
        <div className="space-y-4 xl:col-span-7">
          <div className="space-y-4 rounded-2xl border border-slate-200 bg-white p-4 shadow-sm dark:border-zinc-800 dark:bg-zinc-900/90">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <h3 className="text-sm font-semibold text-slate-900 dark:text-zinc-100">
                {t("sticks.deadzoneMode")}
              </h3>
              <div className="flex items-center gap-1 rounded-xl border border-slate-200 bg-slate-100 p-0.5 text-xs dark:border-zinc-800 dark:bg-zinc-950">
                <button
                  type="button"
                  onClick={() =>
                    updateStick(
                      { deadzone_mode: "Radial", deadzone_y: stick.deadzone_x },
                      true,
                    )
                  }
                  className={`cursor-pointer rounded-lg px-3 py-1 font-medium transition-colors ${
                    stick.deadzone_mode === "Radial"
                      ? "bg-white text-cyan-700 shadow-xs dark:bg-zinc-800 dark:text-cyan-400"
                      : "text-slate-600 dark:text-zinc-400"
                  }`}
                >
                  {t("sticks.radial")}
                </button>
                <button
                  type="button"
                  onClick={() => updateStick({ deadzone_mode: "Elliptical" }, true)}
                  className={`cursor-pointer rounded-lg px-3 py-1 font-medium transition-colors ${
                    stick.deadzone_mode === "Elliptical"
                      ? "bg-white text-cyan-700 shadow-xs dark:bg-zinc-800 dark:text-cyan-400"
                      : "text-slate-600 dark:text-zinc-400"
                  }`}
                >
                  {t("sticks.elliptical")}
                </button>
              </div>
            </div>

            {stick.deadzone_mode === "Radial" ? (
              <SliderRow
                label={t("sticks.deadzone")}
                value={stick.deadzone_x}
                min={0}
                max={0.45}
                step={0.005}
                format={(v) => `${(v * 100).toFixed(1)}%`}
                onChange={(v) => updateStick({ deadzone_x: v, deadzone_y: v })}
              />
            ) : (
              <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                <SliderRow
                  label={t("sticks.deadzoneX")}
                  value={stick.deadzone_x}
                  min={0}
                  max={0.45}
                  step={0.005}
                  format={(v) => `${(v * 100).toFixed(1)}%`}
                  onChange={(v) => updateStick({ deadzone_x: v })}
                />
                <SliderRow
                  label={t("sticks.deadzoneY")}
                  value={stick.deadzone_y}
                  min={0}
                  max={0.45}
                  step={0.005}
                  format={(v) => `${(v * 100).toFixed(1)}%`}
                  onChange={(v) => updateStick({ deadzone_y: v })}
                />
              </div>
            )}

            <SliderRow
              label={t("sticks.outerDeadzone")}
              value={stick.outer_deadzone}
              min={0.5}
              max={1.0}
              step={0.01}
              format={(v) => `${(v * 100).toFixed(0)}%`}
              onChange={(v) => updateStick({ outer_deadzone: v })}
            />

            <div className="border-t border-slate-200 pt-3 dark:border-zinc-800">
              <div className="mb-2 flex items-center justify-between gap-2">
                <div>
                  <div className="text-xs font-semibold text-slate-900 dark:text-zinc-100">
                    {t("sticks.jitterTitle")}
                  </div>
                  <div className="text-[11px] text-slate-500 dark:text-zinc-400">
                    {t("sticks.jitterDesc")}
                  </div>
                </div>
                <button
                  type="button"
                  onClick={() =>
                    updateStick({ jitter_filter_enabled: !stick.jitter_filter_enabled }, true)
                  }
                  className={`relative h-6 w-11 shrink-0 cursor-pointer rounded-full transition-colors ${
                    stick.jitter_filter_enabled
                      ? "bg-cyan-600 dark:bg-cyan-500"
                      : "bg-slate-300 dark:bg-zinc-700"
                  }`}
                >
                  <span
                    className={`absolute top-0.5 h-5 w-5 rounded-full bg-white shadow transition-transform ${
                      stick.jitter_filter_enabled ? "left-[22px]" : "left-0.5"
                    }`}
                  />
                </button>
              </div>
              {stick.jitter_filter_enabled && (
                <div className="grid grid-cols-1 gap-3 pt-1 sm:grid-cols-2">
                  <SliderRow
                    label={t("sticks.jitterAlpha")}
                    value={stick.jitter_alpha}
                    min={0.05}
                    max={1.0}
                    step={0.05}
                    format={(v) => v.toFixed(2)}
                    onChange={(v) => updateStick({ jitter_alpha: v })}
                  />
                  <SliderRow
                    label={t("sticks.jitterThreshold")}
                    value={stick.jitter_threshold}
                    min={0.005}
                    max={0.12}
                    step={0.005}
                    format={(v) => v.toFixed(3)}
                    onChange={(v) => updateStick({ jitter_threshold: v })}
                  />
                </div>
              )}
            </div>
          </div>

          <div className="space-y-3 rounded-2xl border border-slate-200 bg-white p-4 shadow-sm dark:border-zinc-800 dark:bg-zinc-900/90">
            <div className="flex flex-wrap items-start justify-between gap-2">
              <div>
                <h3 className="text-sm font-semibold text-slate-900 dark:text-zinc-100">
                  {t("sticks.curveTitle")}
                </h3>
                <p className="text-[11px] text-slate-500 dark:text-zinc-400">
                  {t("sticks.curveHint")}
                </p>
              </div>
              <div className="flex gap-1">
                {[
                  { label: t("sticks.presetLinear"), gamma: 1.0 },
                  { label: t("sticks.presetPrecision"), gamma: 1.8 },
                  { label: t("sticks.presetAggressive"), gamma: 0.7 },
                ].map((preset) => (
                  <button
                    key={preset.label}
                    type="button"
                    onClick={() => updateStick({ response_gamma: preset.gamma }, true)}
                    className={`cursor-pointer rounded-lg border px-2 py-1 text-[11px] font-medium transition-colors ${
                      Math.abs(stick.response_gamma - preset.gamma) < 0.05
                        ? "border-cyan-500/40 bg-cyan-500/15 text-cyan-700 dark:text-cyan-300"
                        : "border-slate-200 bg-slate-50 text-slate-600 dark:border-zinc-800 dark:bg-zinc-950 dark:text-zinc-400"
                    }`}
                  >
                    {preset.label}
                  </button>
                ))}
              </div>
            </div>

            <CurveEditor
              config={stick}
              telemetryRef={telemetryRef}
              side={side}
              theme={theme}
              onChangeGamma={(g) => updateStick({ response_gamma: g })}
            />

            <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
              <SliderRow
                label={t("sticks.gamma")}
                value={stick.response_gamma}
                min={0.4}
                max={3.0}
                step={0.05}
                format={(v) => v.toFixed(2)}
                onChange={(v) => updateStick({ response_gamma: v })}
              />
              <SliderRow
                label={t("sticks.antiDz")}
                value={stick.anti_deadzone}
                min={0}
                max={0.45}
                step={0.01}
                format={(v) => `${(v * 100).toFixed(0)}%`}
                onChange={(v) => updateStick({ anti_deadzone: v })}
              />
            </div>
          </div>
        </div>
      </div>

      {/* Triggers L2 / R2 */}
      <div className="rounded-2xl border border-slate-200 bg-white p-4 shadow-sm dark:border-zinc-800 dark:bg-zinc-900/90">
        <h3 className="mb-4 text-sm font-semibold text-slate-900 dark:text-zinc-100">
          {t("sticks.triggersTitle")}
        </h3>

        <div className="grid grid-cols-1 gap-5 md:grid-cols-2">
          {(["l2", "r2"] as const).map((which) => {
            const cfg = profile[which];
            return (
              <div
                key={which}
                className="space-y-3 rounded-xl border border-slate-200 bg-slate-50/70 p-4 dark:border-zinc-800 dark:bg-zinc-950/60"
              >
                <TriggerBar
                  label={which.toUpperCase()}
                  which={which}
                  telemetryRef={telemetryRef}
                  config={cfg}
                />

                <div className="flex flex-wrap gap-1.5">
                  <button
                    type="button"
                    onClick={() =>
                      updateTrigger(which, { min_threshold: 0.05, max_threshold: 1.0, hair_trigger_digital: false }, true)
                    }
                    className="cursor-pointer rounded-lg border border-slate-200 bg-white px-2.5 py-1 text-[11px] font-medium text-slate-700 hover:border-cyan-500/40 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-300"
                  >
                    {t("sticks.triggerPresetNormal")}
                  </button>
                  <button
                    type="button"
                    onClick={() =>
                      updateTrigger(which, { min_threshold: 0.05, max_threshold: 0.35, hair_trigger_digital: false }, true)
                    }
                    className="cursor-pointer rounded-lg border border-slate-200 bg-white px-2.5 py-1 text-[11px] font-medium text-slate-700 hover:border-cyan-500/40 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-300"
                  >
                    {t("sticks.triggerPresetHair")}
                  </button>
                  <button
                    type="button"
                    onClick={() =>
                      updateTrigger(which, { min_threshold: 0.08, max_threshold: 0.25, hair_trigger_digital: true }, true)
                    }
                    className="cursor-pointer rounded-lg border border-slate-200 bg-white px-2.5 py-1 text-[11px] font-medium text-slate-700 hover:border-cyan-500/40 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-300"
                  >
                    {t("sticks.triggerPresetInstant")}
                  </button>
                </div>

                <SliderRow
                  label={t("sticks.triggerMin")}
                  value={cfg.min_threshold}
                  min={0.01}
                  max={0.6}
                  step={0.01}
                  format={(v) => `${(v * 100).toFixed(0)}%`}
                  onChange={(v) => updateTrigger(which, { min_threshold: v })}
                />
                <SliderRow
                  label={t("sticks.triggerMax")}
                  value={cfg.max_threshold}
                  min={0.1}
                  max={1.0}
                  step={0.01}
                  format={(v) => `${(v * 100).toFixed(0)}%`}
                  onChange={(v) => updateTrigger(which, { max_threshold: v })}
                />

                <div className="flex items-center justify-between pt-1">
                  <span className="text-xs font-medium text-slate-700 dark:text-zinc-300">
                    {t("sticks.triggerDigital")}
                  </span>
                  <button
                    type="button"
                    onClick={() =>
                      updateTrigger(which, { hair_trigger_digital: !cfg.hair_trigger_digital }, true)
                    }
                    className={`relative h-6 w-11 cursor-pointer rounded-full transition-colors ${
                      cfg.hair_trigger_digital
                        ? "bg-cyan-600 dark:bg-cyan-500"
                        : "bg-slate-300 dark:bg-zinc-700"
                    }`}
                  >
                    <span
                      className={`absolute top-0.5 h-5 w-5 rounded-full bg-white shadow transition-transform ${
                        cfg.hair_trigger_digital ? "left-[22px]" : "left-0.5"
                      }`}
                    />
                  </button>
                </div>
              </div>
            );
          })}
        </div>
      </div>
    </div>
  );
}
