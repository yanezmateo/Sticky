import { useEffect, useRef, useState, type MutableRefObject } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  ArrowDown,
  ArrowUp,
  Info,
  Keyboard,
  Plus,
  RotateCcw,
  Trash2,
  Zap,
} from "lucide-react";
import { ButtonPicker } from "../components/ButtonPicker";
import { useI18n } from "../i18n";
import {
  BUTTON_META,
  INPUT_BUTTONS,
  SCAN_CODE_ENTRIES,
  codeToScanCode,
  formatScanCode,
  isButtonPressed,
  type BindTarget,
  type ButtonCategory,
  type InputButton,
  type MacroAction,
  type MacroDef,
  type MacroStep,
  type Profile,
  type TelemetryFrame,
} from "../types/protocol";

interface BindsMacrosPageProps {
  telemetryRef: MutableRefObject<TelemetryFrame>;
  profile: Profile;
  onUpdateProfile: (updater: (prev: Profile) => Profile, options?: { immediate?: boolean }) => void;
}

const CATEGORY_ORDER: { id: ButtonCategory; key: string }[] = [
  { id: "face", key: "binds.catFace" },
  { id: "shoulder", key: "binds.catShoulder" },
  { id: "dpad", key: "binds.catDpad" },
  { id: "system", key: "binds.catSystem" },
  { id: "edge", key: "binds.catEdge" },
];

function formatTarget(target: BindTarget | undefined, macros: MacroDef[], t: (k: string) => string): string {
  if (!target) return t("binds.original");
  if (target === "Disabled") return t("binds.disabled");
  if ("GamepadButton" in target) return BUTTON_META[target.GamepadButton].ps;
  if ("Key" in target) return `Key: ${formatScanCode(target.Key.scan_code, target.Key.extended)}`;
  if ("MouseButton" in target) return `Mouse ${target.MouseButton.button}`;
  if ("Macro" in target) {
    const found = macros.find((m) => m.id === target.Macro.macro_id);
    return found ? `Macro: ${found.name}` : "Macro (?)";
  }
  return t("binds.original");
}

function formatAction(action: MacroAction): string {
  if (action === "Delay") return "Delay";
  if ("PressButton" in action) return `↓ ${BUTTON_META[action.PressButton].ps}`;
  if ("ReleaseButton" in action) return `↑ ${BUTTON_META[action.ReleaseButton].ps}`;
  if ("PressKey" in action) return `↓ ${formatScanCode(action.PressKey.scan_code, action.PressKey.extended)}`;
  if ("ReleaseKey" in action) return `↑ ${formatScanCode(action.ReleaseKey.scan_code, action.ReleaseKey.extended)}`;
  return "—";
}

function isActionKind(action: MacroAction): "PressButton" | "ReleaseButton" | "PressKey" | "ReleaseKey" | "Delay" {
  if (action === "Delay") return "Delay";
  if ("PressButton" in action) return "PressButton";
  if ("ReleaseButton" in action) return "ReleaseButton";
  if ("PressKey" in action) return "PressKey";
  return "ReleaseKey";
}

export function BindsMacrosPage({
  telemetryRef,
  profile,
  onUpdateProfile,
}: BindsMacrosPageProps) {
  const { t } = useI18n();
  const [uipiWarning, setUipiWarning] = useState<string>("");
  const [pickerBtn, setPickerBtn] = useState<InputButton | null>(null);
  const [macroTargetPicker, setMacroTargetPicker] = useState<string | null>(null);
  const [selectedMacroId, setSelectedMacroId] = useState<string | null>(
    profile.macros[0]?.id ?? null,
  );
  const [newStepKind, setNewStepKind] = useState<"PressButton" | "ReleaseButton" | "PressKey" | "ReleaseKey" | "Delay">("PressButton");
  const [newStepBtn, setNewStepBtn] = useState<InputButton>("Cross");
  const [newStepKeyCode, setNewStepKeyCode] = useState<string>("Space");
  const [capturingStepKey, setCapturingStepKey] = useState<boolean>(false);
  const [newStepDelay, setNewStepDelay] = useState<number>(40);

  const indicatorRefs = useRef<Partial<Record<InputButton, HTMLSpanElement | null>>>({});

  useEffect(() => {
    if (typeof window !== "undefined" && "__TAURI_INTERNALS__" in window) {
      invoke<string>("get_uipi_warning")
        .then(setUipiWarning)
        .catch(() => {});
    }
  }, []);

  // Capture physical scan code for Sequence macro key steps
  useEffect(() => {
    if (!capturingStepKey) return;
    const onKeyDown = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      const entry = codeToScanCode(e.code);
      if (entry) {
        setNewStepKeyCode(entry.code);
      }
      setCapturingStepKey(false);
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [capturingStepKey]);

  // Keep selected macro valid when switching profiles
  useEffect(() => {
    if (selectedMacroId && profile.macros.some((m) => m.id === selectedMacroId)) return;
    setSelectedMacroId(profile.macros[0]?.id ?? null);
  }, [profile.id, profile.macros, selectedMacroId]);

  // Live pressed dots without triggering React re-renders
  useEffect(() => {
    let rafId = 0;
    const tick = () => {
      const mask = telemetryRef.current.raw_buttons;
      for (let i = 0; i < INPUT_BUTTONS.length; i++) {
        const b = INPUT_BUTTONS[i];
        const el = indicatorRefs.current[b];
        if (!el) continue;
        const pressed = isButtonPressed(mask, b);
        el.dataset.active = pressed ? "1" : "0";
        el.style.opacity = pressed ? "1" : "0.2";
        el.style.transform = pressed ? "scale(1.25)" : "scale(1)";
      }
      rafId = requestAnimationFrame(tick);
    };
    rafId = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(rafId);
  }, [telemetryRef]);

  const setRemap = (btn: InputButton, target: BindTarget | undefined) => {
    onUpdateProfile(
      (prev) => {
        const nextRemaps = { ...prev.remaps };
        if (!target) {
          delete nextRemaps[btn];
        } else {
          nextRemaps[btn] = target;
        }
        return { ...prev, remaps: nextRemaps };
      },
      { immediate: true },
    );
  };

  const addMacro = () => {
    const id = `macro-${Date.now()}`;
    const nextMacro: MacroDef = {
      id,
      name: `Macro ${profile.macros.length + 1}`,
      mode: { Turbo: { hz: 12 } },
      target: { GamepadButton: "Cross" },
      steps: [],
    };
    onUpdateProfile(
      (prev) => ({ ...prev, macros: [...prev.macros, nextMacro] }),
      { immediate: true },
    );
    setSelectedMacroId(id);
  };

  const updateMacro = (id: string, fn: (m: MacroDef) => MacroDef, immediate = true) => {
    onUpdateProfile(
      (prev) => ({
        ...prev,
        macros: prev.macros.map((m) => (m.id === id ? fn(m) : m)),
      }),
      { immediate },
    );
  };

  const deleteMacro = (id: string) => {
    onUpdateProfile(
      (prev) => {
        const nextRemaps = { ...prev.remaps };
        for (const [k, v] of Object.entries(nextRemaps)) {
          if (v && typeof v === "object" && "Macro" in v && v.Macro.macro_id === id) {
            delete nextRemaps[k as InputButton];
          }
        }
        return {
          ...prev,
          remaps: nextRemaps,
          macros: prev.macros.filter((m) => m.id !== id),
        };
      },
      { immediate: true },
    );
  };

  const activeMacro = profile.macros.find((m) => m.id === selectedMacroId) ?? null;

  const appendStep = (macro: MacroDef, stepsToAdd: MacroStep[]) => {
    updateMacro(macro.id, (m) => ({ ...m, steps: [...m.steps, ...stepsToAdd] }));
  };

  const selectedKeyEntry =
    SCAN_CODE_ENTRIES.find((e) => e.code === newStepKeyCode) ??
    ({ code: "Space", label: "Space", scan_code: 0x39, extended: false } as const);

  const buildNewStep = (): MacroStep => {
    if (newStepKind === "Delay") return { action: "Delay", delay_ms: newStepDelay };
    if (newStepKind === "PressButton") return { action: { PressButton: newStepBtn }, delay_ms: newStepDelay };
    if (newStepKind === "ReleaseButton") return { action: { ReleaseButton: newStepBtn }, delay_ms: newStepDelay };
    if (newStepKind === "PressKey") {
      return {
        action: {
          PressKey: {
            scan_code: selectedKeyEntry.scan_code,
            extended: selectedKeyEntry.extended,
          },
        },
        delay_ms: newStepDelay,
      };
    }
    return {
      action: {
        ReleaseKey: {
          scan_code: selectedKeyEntry.scan_code,
          extended: selectedKeyEntry.extended,
        },
      },
      delay_ms: newStepDelay,
    };
  };

  return (
    <div className="space-y-5">
      <div>
        <h1 className="text-xl font-bold tracking-tight text-slate-900 dark:text-zinc-100">
          {t("binds.title")}
        </h1>
        <p className="text-xs text-slate-500 dark:text-zinc-400">{t("binds.subtitle")}</p>
      </div>

      {/* UIPI Notice */}
      {uipiWarning && (
        <div className="flex items-start gap-2.5 rounded-xl border border-amber-500/30 bg-amber-500/8 px-4 py-2.5 text-xs text-amber-800 dark:text-amber-300">
          <Info className="mt-0.5 h-4 w-4 shrink-0" />
          <p className="leading-relaxed">{uipiWarning}</p>
        </div>
      )}

      <div data-tour="binds-controls" className="grid grid-cols-1 gap-5 xl:grid-cols-12">
        {/* Button Remapping */}
        <div className="space-y-4 xl:col-span-7">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h2 className="text-sm font-semibold text-slate-900 dark:text-zinc-100">
              {t("binds.buttonsSection")}
            </h2>
            <span className="text-[11px] text-slate-500 dark:text-zinc-400">
              {t("binds.l2r2Note")}
            </span>
          </div>

          {CATEGORY_ORDER.map((cat) => {
            const buttons = INPUT_BUTTONS.filter((b) => BUTTON_META[b].category === cat.id);
            return (
              <div
                key={cat.id}
                className="rounded-2xl border border-slate-200 bg-white p-4 shadow-sm dark:border-zinc-800 dark:bg-zinc-900/90"
              >
                <h3 className="mb-3 text-xs font-semibold uppercase tracking-wider text-slate-500 dark:text-zinc-400">
                  {t(cat.key)}
                </h3>
                <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                  {buttons.map((btn) => {
                    const meta = BUTTON_META[btn];
                    const mapped = profile.remaps[btn];
                    const isCustom = mapped !== undefined;
                    return (
                      <div
                        key={btn}
                        className={`flex items-center justify-between gap-2 rounded-xl border px-3 py-2 text-xs transition-colors ${
                          isCustom
                            ? "border-cyan-500/40 bg-cyan-500/5"
                            : "border-slate-200 bg-slate-50/70 dark:border-zinc-800 dark:bg-zinc-950/60"
                        }`}
                      >
                        <div className="flex min-w-0 items-center gap-2">
                          <span
                            ref={(el) => {
                              indicatorRefs.current[btn] = el;
                            }}
                            className="h-2 w-2 shrink-0 rounded-full bg-cyan-500 transition-all duration-75 dark:bg-cyan-400"
                            style={{ opacity: 0.2 }}
                          />
                          <div className="min-w-0">
                            <div className="truncate font-medium text-slate-900 dark:text-zinc-100">
                              {meta.ps}
                            </div>
                            <div
                              className={`truncate font-mono text-[11px] ${
                                isCustom
                                  ? "font-semibold text-cyan-700 dark:text-cyan-400"
                                  : "text-slate-500 dark:text-zinc-500"
                              }`}
                            >
                              → {formatTarget(mapped, profile.macros, t)}
                            </div>
                          </div>
                        </div>

                        <div className="flex shrink-0 items-center gap-1">
                          {isCustom && (
                            <button
                              type="button"
                              title={t("binds.restore")}
                              onClick={() => setRemap(btn, undefined)}
                              className="cursor-pointer rounded-lg p-1.5 text-slate-500 hover:bg-slate-200 hover:text-slate-900 dark:text-zinc-400 dark:hover:bg-zinc-800 dark:hover:text-zinc-100"
                            >
                              <RotateCcw className="h-3.5 w-3.5" />
                            </button>
                          )}
                          <button
                            type="button"
                            onClick={() => setPickerBtn(btn)}
                            className="cursor-pointer rounded-lg border border-slate-300 bg-white px-2.5 py-1 text-[11px] font-medium text-slate-700 hover:border-cyan-500/50 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-200"
                          >
                            {t("binds.configure")}
                          </button>
                        </div>
                      </div>
                    );
                  })}
                </div>
              </div>
            );
          })}
        </div>

        {/* Macro Editor */}
        <div className="space-y-4 xl:col-span-5">
          <div className="flex items-center justify-between gap-2">
            <h2 className="flex items-center gap-1.5 text-sm font-semibold text-slate-900 dark:text-zinc-100">
              <Zap className="h-4 w-4 text-cyan-600 dark:text-cyan-400" />
              {t("binds.macrosSection")}
            </h2>
            <button
              type="button"
              onClick={addMacro}
              className="inline-flex cursor-pointer items-center gap-1 rounded-xl bg-cyan-600 px-3 py-1.5 text-xs font-semibold text-white hover:bg-cyan-500 active:scale-[0.98] dark:bg-cyan-500 dark:text-zinc-950"
            >
              <Plus className="h-3.5 w-3.5" />
              {t("binds.addMacro")}
            </button>
          </div>

          <div className="rounded-2xl border border-slate-200 bg-white p-4 shadow-sm dark:border-zinc-800 dark:bg-zinc-900/90">
            {profile.macros.length === 0 ? (
              <p className="py-6 text-center text-xs text-slate-500 dark:text-zinc-400">
                {t("binds.noMacros")}
              </p>
            ) : (
              <div className="space-y-4">
                <div className="flex flex-wrap gap-1.5">
                  {profile.macros.map((m) => (
                    <button
                      key={m.id}
                      type="button"
                      onClick={() => setSelectedMacroId(m.id)}
                      className={`cursor-pointer rounded-xl border px-3 py-1.5 text-xs font-medium transition-colors ${
                        activeMacro?.id === m.id
                          ? "border-cyan-500 bg-cyan-500/15 text-cyan-700 dark:text-cyan-300"
                          : "border-slate-200 bg-slate-50 text-slate-600 dark:border-zinc-800 dark:bg-zinc-950 dark:text-zinc-400"
                      }`}
                    >
                      {m.name}
                    </button>
                  ))}
                </div>

                {activeMacro && (
                  <div className="space-y-3 border-t border-slate-200 pt-3 dark:border-zinc-800">
                    <div className="flex items-center gap-2">
                      <input
                        type="text"
                        value={activeMacro.name}
                        onChange={(e) =>
                          updateMacro(activeMacro.id, (m) => ({ ...m, name: e.target.value }), false)
                        }
                        className="flex-1 rounded-xl border border-slate-300 bg-slate-50 px-3 py-1.5 text-xs font-medium text-slate-900 outline-none focus:border-cyan-500 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
                      />
                      <button
                        type="button"
                        onClick={() => deleteMacro(activeMacro.id)}
                        title={t("binds.deleteMacro")}
                        className="cursor-pointer rounded-xl border border-rose-500/30 bg-rose-500/10 p-2 text-rose-600 hover:bg-rose-500/20 dark:text-rose-400"
                      >
                        <Trash2 className="h-3.5 w-3.5" />
                      </button>
                    </div>

                    {/* Mode selector */}
                    <div className="grid grid-cols-3 gap-1 rounded-xl border border-slate-200 bg-slate-100 p-1 text-xs dark:border-zinc-800 dark:bg-zinc-950">
                      <button
                        type="button"
                        onClick={() =>
                          updateMacro(activeMacro.id, (m) => ({ ...m, mode: "Sequence" }))
                        }
                        className={`cursor-pointer rounded-lg py-1 font-medium ${
                          activeMacro.mode === "Sequence"
                            ? "bg-white text-cyan-700 shadow-xs dark:bg-zinc-800 dark:text-cyan-400"
                            : "text-slate-600 dark:text-zinc-400"
                        }`}
                      >
                        {t("binds.modeSequence")}
                      </button>
                      <button
                        type="button"
                        onClick={() =>
                          updateMacro(activeMacro.id, (m) => ({
                            ...m,
                            mode: { Turbo: { hz: typeof m.mode === "object" ? m.mode.Turbo.hz : 12 } },
                          }))
                        }
                        className={`cursor-pointer rounded-lg py-1 font-medium ${
                          typeof activeMacro.mode === "object"
                            ? "bg-white text-cyan-700 shadow-xs dark:bg-zinc-800 dark:text-cyan-400"
                            : "text-slate-600 dark:text-zinc-400"
                        }`}
                      >
                        {t("binds.modeTurbo")}
                      </button>
                      <button
                        type="button"
                        onClick={() =>
                          updateMacro(activeMacro.id, (m) => ({ ...m, mode: "Toggle" }))
                        }
                        className={`cursor-pointer rounded-lg py-1 font-medium ${
                          activeMacro.mode === "Toggle"
                            ? "bg-white text-cyan-700 shadow-xs dark:bg-zinc-800 dark:text-cyan-400"
                            : "text-slate-600 dark:text-zinc-400"
                        }`}
                      >
                        {t("binds.modeToggle")}
                      </button>
                    </div>

                    {/* Turbo / Toggle config */}
                    {activeMacro.mode !== "Sequence" && (
                      <div className="space-y-3 rounded-xl bg-slate-50 p-3 dark:bg-zinc-950/70">
                        {typeof activeMacro.mode === "object" && (
                          <div className="space-y-1">
                            <div className="flex justify-between text-xs">
                              <span className="text-slate-600 dark:text-zinc-300">
                                {t("binds.turboHz")}
                              </span>
                              <span className="font-mono font-semibold text-cyan-700 dark:text-cyan-400">
                                {activeMacro.mode.Turbo.hz} Hz
                              </span>
                            </div>
                            <input
                              type="range"
                              min={5}
                              max={30}
                              step={1}
                              value={activeMacro.mode.Turbo.hz}
                              onChange={(e) => {
                                const hz = parseInt(e.target.value, 10);
                                updateMacro(
                                  activeMacro.id,
                                  (m) => ({ ...m, mode: { Turbo: { hz } } }),
                                  false,
                                );
                              }}
                              className="w-full"
                            />
                          </div>
                        )}

                        <div className="flex items-center justify-between gap-2 text-xs">
                          <span className="text-slate-600 dark:text-zinc-300">
                            {t("binds.macroTarget")}:
                          </span>
                          <button
                            type="button"
                            onClick={() => setMacroTargetPicker(activeMacro.id)}
                            className="cursor-pointer rounded-lg border border-slate-300 bg-white px-3 py-1 font-mono font-medium text-slate-800 hover:border-cyan-500/50 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-200"
                          >
                            {formatTarget(activeMacro.target ?? undefined, profile.macros, t)}
                          </button>
                        </div>
                      </div>
                    )}

                    {/* Sequence steps editor */}
                    {activeMacro.mode === "Sequence" && (
                      <div className="space-y-3">
                        <div className="max-h-56 space-y-1.5 overflow-y-auto pr-1">
                          {activeMacro.steps.length === 0 ? (
                            <p className="py-4 text-center text-xs text-slate-500 dark:text-zinc-400">
                              {t("binds.emptySteps")}
                            </p>
                          ) : (
                            activeMacro.steps.map((step, idx) => (
                              <div
                                key={`${idx}-${isActionKind(step.action)}`}
                                className="flex items-center justify-between gap-2 rounded-xl border border-slate-200 bg-slate-50 px-2.5 py-1.5 text-xs dark:border-zinc-800 dark:bg-zinc-950/70"
                              >
                                <span className="font-mono font-medium text-slate-800 dark:text-zinc-200">
                                  {idx + 1}. {formatAction(step.action)}
                                </span>
                                <div className="flex items-center gap-1">
                                  <input
                                    type="number"
                                    min={0}
                                    max={5000}
                                    value={step.delay_ms}
                                    onChange={(e) => {
                                      const val = Math.max(0, parseInt(e.target.value || "0", 10));
                                      updateMacro(
                                        activeMacro.id,
                                        (m) => ({
                                          ...m,
                                          steps: m.steps.map((s, i) =>
                                            i === idx ? { ...s, delay_ms: val } : s,
                                          ),
                                        }),
                                        false,
                                      );
                                    }}
                                    className="w-16 rounded-lg border border-slate-300 bg-white px-1.5 py-0.5 text-right font-mono text-[11px] dark:border-zinc-700 dark:bg-zinc-900"
                                  />
                                  <span className="text-[10px] text-slate-500">ms</span>
                                  <button
                                    type="button"
                                    disabled={idx === 0}
                                    onClick={() =>
                                      updateMacro(activeMacro.id, (m) => {
                                        const arr = [...m.steps];
                                        [arr[idx - 1], arr[idx]] = [arr[idx], arr[idx - 1]];
                                        return { ...m, steps: arr };
                                      })
                                    }
                                    className="cursor-pointer rounded p-1 text-slate-500 hover:bg-slate-200 disabled:opacity-30 dark:hover:bg-zinc-800"
                                  >
                                    <ArrowUp className="h-3 w-3" />
                                  </button>
                                  <button
                                    type="button"
                                    disabled={idx === activeMacro.steps.length - 1}
                                    onClick={() =>
                                      updateMacro(activeMacro.id, (m) => {
                                        const arr = [...m.steps];
                                        [arr[idx + 1], arr[idx]] = [arr[idx], arr[idx + 1]];
                                        return { ...m, steps: arr };
                                      })
                                    }
                                    className="cursor-pointer rounded p-1 text-slate-500 hover:bg-slate-200 disabled:opacity-30 dark:hover:bg-zinc-800"
                                  >
                                    <ArrowDown className="h-3 w-3" />
                                  </button>
                                  <button
                                    type="button"
                                    onClick={() =>
                                      updateMacro(activeMacro.id, (m) => ({
                                        ...m,
                                        steps: m.steps.filter((_, i) => i !== idx),
                                      }))
                                    }
                                    className="cursor-pointer rounded p-1 text-rose-500 hover:bg-rose-500/15"
                                  >
                                    <Trash2 className="h-3 w-3" />
                                  </button>
                                </div>
                              </div>
                            ))
                          )}
                        </div>

                        <div className="space-y-2 rounded-xl border border-slate-200 bg-slate-50 p-3 dark:border-zinc-800 dark:bg-zinc-950/70">
                          <div className="flex flex-wrap gap-2">
                            <select
                              value={newStepKind}
                              onChange={(e) => {
                                setCapturingStepKey(false);
                                setNewStepKind(e.target.value as typeof newStepKind);
                              }}
                              className="rounded-lg border border-slate-300 bg-white px-2 py-1 text-xs dark:border-zinc-700 dark:bg-zinc-900"
                            >
                              <option value="PressButton">{t("binds.actionPressButton")}</option>
                              <option value="ReleaseButton">{t("binds.actionReleaseButton")}</option>
                              <option value="PressKey">{t("binds.actionPressKey")}</option>
                              <option value="ReleaseKey">{t("binds.actionReleaseKey")}</option>
                              <option value="Delay">{t("binds.actionDelay")}</option>
                            </select>

                            {(newStepKind === "PressButton" || newStepKind === "ReleaseButton") && (
                              <select
                                value={newStepBtn}
                                onChange={(e) => setNewStepBtn(e.target.value as InputButton)}
                                className="rounded-lg border border-slate-300 bg-white px-2 py-1 text-xs dark:border-zinc-700 dark:bg-zinc-900"
                              >
                                {INPUT_BUTTONS.map((b) => (
                                  <option key={b} value={b}>
                                    {BUTTON_META[b].ps}
                                  </option>
                                ))}
                              </select>
                            )}

                            {(newStepKind === "PressKey" || newStepKind === "ReleaseKey") && (
                              <div className="flex items-center gap-1">
                                <select
                                  value={newStepKeyCode}
                                  onChange={(e) => setNewStepKeyCode(e.target.value)}
                                  className="rounded-lg border border-slate-300 bg-white px-2 py-1 font-mono text-xs dark:border-zinc-700 dark:bg-zinc-900"
                                >
                                  {SCAN_CODE_ENTRIES.map((entry) => (
                                    <option key={entry.code} value={entry.code}>
                                      {entry.label}
                                    </option>
                                  ))}
                                </select>
                                <button
                                  type="button"
                                  title={capturingStepKey ? t("binds.pressKeyPrompt") : t("binds.captureKey")}
                                  onClick={() => setCapturingStepKey((v) => !v)}
                                  className={`cursor-pointer rounded-lg border p-1.5 transition-colors ${
                                    capturingStepKey
                                      ? "border-cyan-500 bg-cyan-500/15 text-cyan-700 animate-pulse dark:text-cyan-300"
                                      : "border-slate-300 bg-white text-slate-600 hover:border-cyan-500/50 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-300"
                                  }`}
                                >
                                  <Keyboard className="h-3.5 w-3.5" />
                                </button>
                              </div>
                            )}

                            <input
                              type="number"
                              min={0}
                              max={5000}
                              value={newStepDelay}
                              onChange={(e) =>
                                setNewStepDelay(Math.max(0, parseInt(e.target.value || "0", 10)))
                              }
                              className="w-16 rounded-lg border border-slate-300 bg-white px-2 py-1 text-right font-mono text-xs dark:border-zinc-700 dark:bg-zinc-900"
                            />
                          </div>

                          <div className="flex gap-2">
                            <button
                              type="button"
                              onClick={() => appendStep(activeMacro, [buildNewStep()])}
                              className="cursor-pointer rounded-lg bg-cyan-600 px-3 py-1.5 text-xs font-semibold text-white hover:bg-cyan-500 dark:bg-cyan-500 dark:text-zinc-950"
                            >
                              {t("binds.addStep")}
                            </button>
                            {newStepKind !== "Delay" && (
                              <button
                                type="button"
                                onClick={() => {
                                  if (newStepKind === "PressKey" || newStepKind === "ReleaseKey") {
                                    const keyData = {
                                      scan_code: selectedKeyEntry.scan_code,
                                      extended: selectedKeyEntry.extended,
                                    };
                                    appendStep(activeMacro, [
                                      { action: { PressKey: keyData }, delay_ms: 40 },
                                      { action: { ReleaseKey: keyData }, delay_ms: 40 },
                                    ]);
                                  } else {
                                    appendStep(activeMacro, [
                                      { action: { PressButton: newStepBtn }, delay_ms: 40 },
                                      { action: { ReleaseButton: newStepBtn }, delay_ms: 40 },
                                    ]);
                                  }
                                }}
                                className="cursor-pointer rounded-lg border border-cyan-500/40 bg-cyan-500/10 px-3 py-1.5 text-xs font-semibold text-cyan-700 hover:bg-cyan-500/20 dark:text-cyan-300"
                              >
                                {t("binds.addTap")} (
                                {newStepKind === "PressKey" || newStepKind === "ReleaseKey"
                                  ? selectedKeyEntry.label
                                  : BUTTON_META[newStepBtn].short}
                                )
                              </button>
                            )}
                          </div>
                        </div>
                      </div>
                    )}
                  </div>
                )}
              </div>
            )}
          </div>
        </div>
      </div>

      {/* Button Remap Picker */}
      <ButtonPicker
        open={pickerBtn !== null}
        title={pickerBtn ? `${t("binds.pickerTitle")} ${BUTTON_META[pickerBtn].ps}` : ""}
        current={pickerBtn ? profile.remaps[pickerBtn] : undefined}
        macros={profile.macros}
        onSelect={(target) => {
          if (pickerBtn) setRemap(pickerBtn, target);
        }}
        onClose={() => setPickerBtn(null)}
      />

      {/* Macro Target Picker */}
      <ButtonPicker
        open={macroTargetPicker !== null}
        title={t("binds.macroTarget")}
        current={activeMacro?.target ?? undefined}
        macros={profile.macros}
        allowOriginal={false}
        allowMacro={false}
        allowDisabled={false}
        onSelect={(target) => {
          if (macroTargetPicker && target) {
            updateMacro(macroTargetPicker, (m) => ({ ...m, target }));
          }
        }}
        onClose={() => setMacroTargetPicker(null)}
      />
    </div>
  );
}
