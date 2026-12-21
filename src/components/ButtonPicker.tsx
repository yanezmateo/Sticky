import { useEffect, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { Keyboard, X } from "lucide-react";
import { useI18n } from "../i18n";
import {
  BUTTON_META,
  INPUT_BUTTONS,
  MOUSE_BUTTONS,
  SCAN_CODE_ENTRIES,
  codeToScanCode,
  formatScanCode,
  type BindTarget,
  type InputButton,
  type MacroDef,
  type MouseBtn,
} from "../types/protocol";

type PickerTab = "original" | "gamepad" | "key" | "mouse" | "macro" | "disabled";

interface ButtonPickerProps {
  open: boolean;
  title: string;
  current: BindTarget | undefined;
  macros: MacroDef[];
  allowOriginal?: boolean;
  allowMacro?: boolean;
  allowDisabled?: boolean;
  onSelect: (target: BindTarget | undefined) => void;
  onClose: () => void;
}

function initialTab(current: BindTarget | undefined): PickerTab {
  if (!current) return "original";
  if (current === "Disabled") return "disabled";
  if ("GamepadButton" in current) return "gamepad";
  if ("Key" in current) return "key";
  if ("MouseButton" in current) return "mouse";
  if ("Macro" in current) return "macro";
  return "original";
}

export function ButtonPicker({
  open,
  title,
  current,
  macros,
  allowOriginal = true,
  allowMacro = true,
  allowDisabled = true,
  onSelect,
  onClose,
}: ButtonPickerProps) {
  const { t } = useI18n();
  const [tab, setTab] = useState<PickerTab>(() => initialTab(current));
  const [listeningKey, setListeningKey] = useState(false);

  useEffect(() => {
    if (open) {
      setTab(initialTab(current));
      setListeningKey(false);
    }
  }, [open, current]);

  useEffect(() => {
    if (!open || !listeningKey) return;
    const onKeyDown = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      const entry = codeToScanCode(e.code);
      if (entry) {
        onSelect({ Key: { scan_code: entry.scan_code, extended: entry.extended } });
        setListeningKey(false);
        onClose();
      }
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [open, listeningKey, onSelect, onClose]);

  const tabs: { id: PickerTab; label: string; show: boolean }[] = [
    { id: "original", label: t("binds.tabOriginal"), show: allowOriginal },
    { id: "gamepad", label: t("binds.tabGamepad"), show: true },
    { id: "key", label: t("binds.tabKey"), show: true },
    { id: "mouse", label: t("binds.tabMouse"), show: true },
    { id: "macro", label: t("binds.tabMacro"), show: allowMacro },
    { id: "disabled", label: t("binds.tabDisabled"), show: allowDisabled },
  ];

  const handleGamepad = (btn: InputButton) => {
    onSelect({ GamepadButton: btn });
    onClose();
  };

  const handleMouse = (button: MouseBtn) => {
    onSelect({ MouseButton: { button } });
    onClose();
  };

  return (
    <AnimatePresence>
      {open && (
        <motion.div
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          transition={{ duration: 0.15 }}
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4 backdrop-blur-xs"
          onClick={onClose}
        >
          <motion.div
            initial={{ opacity: 0, scale: 0.96, y: 8 }}
            animate={{ opacity: 1, scale: 1, y: 0 }}
            exit={{ opacity: 0, scale: 0.96, y: 8 }}
            transition={{ duration: 0.18 }}
            onClick={(e) => e.stopPropagation()}
            className="flex max-h-[85vh] w-full max-w-xl flex-col overflow-hidden rounded-2xl border border-slate-200 bg-white shadow-2xl dark:border-zinc-700 dark:bg-zinc-900"
          >
            <div className="flex items-center justify-between border-b border-slate-200 px-5 py-3.5 dark:border-zinc-800">
              <h3 className="text-sm font-semibold text-slate-900 dark:text-zinc-100">{title}</h3>
              <button
                type="button"
                onClick={onClose}
                className="cursor-pointer rounded-lg p-1 text-slate-500 hover:bg-slate-100 hover:text-slate-900 dark:text-zinc-400 dark:hover:bg-zinc-800 dark:hover:text-zinc-100"
              >
                <X className="h-4 w-4" />
              </button>
            </div>

            <div className="flex flex-wrap gap-1 border-b border-slate-200 bg-slate-50 px-4 py-2 dark:border-zinc-800 dark:bg-zinc-950/60">
              {tabs
                .filter((tb) => tb.show)
                .map((tb) => (
                  <button
                    key={tb.id}
                    type="button"
                    onClick={() => {
                      setTab(tb.id);
                      setListeningKey(false);
                    }}
                    className={`cursor-pointer rounded-lg px-3 py-1.5 text-xs font-medium transition-colors ${
                      tab === tb.id
                        ? "bg-cyan-600 text-white dark:bg-cyan-500 dark:text-zinc-950"
                        : "text-slate-600 hover:bg-slate-200/70 dark:text-zinc-400 dark:hover:bg-zinc-800"
                    }`}
                  >
                    {tb.label}
                  </button>
                ))}
            </div>

            <div className="flex-1 overflow-y-auto p-5">
              {tab === "original" && (
                <div className="flex flex-col items-center gap-3 py-6 text-center">
                  <p className="text-sm text-slate-600 dark:text-zinc-300">
                    {t("binds.original")} (passthrough)
                  </p>
                  <button
                    type="button"
                    onClick={() => {
                      onSelect(undefined);
                      onClose();
                    }}
                    className="cursor-pointer rounded-xl bg-cyan-600 px-4 py-2 text-xs font-semibold text-white hover:bg-cyan-500 dark:bg-cyan-500 dark:text-zinc-950"
                  >
                    {t("binds.restore")}
                  </button>
                </div>
              )}

              {tab === "gamepad" && (
                <div className="grid grid-cols-2 gap-2 sm:grid-cols-3">
                  {INPUT_BUTTONS.map((btn) => {
                    const meta = BUTTON_META[btn];
                    const selected =
                      current !== undefined &&
                      typeof current === "object" &&
                      "GamepadButton" in current &&
                      current.GamepadButton === btn;
                    return (
                      <button
                        key={btn}
                        type="button"
                        onClick={() => handleGamepad(btn)}
                        className={`cursor-pointer rounded-xl border px-3 py-2 text-left text-xs transition-all hover:border-cyan-500/50 ${
                          selected
                            ? "border-cyan-500 bg-cyan-500/15 font-semibold text-cyan-700 dark:text-cyan-300"
                            : "border-slate-200 bg-slate-50 text-slate-800 dark:border-zinc-800 dark:bg-zinc-950/60 dark:text-zinc-200"
                        }`}
                      >
                        <div className="font-medium">{meta.ps}</div>
                        <div className="text-[10px] text-slate-500 dark:text-zinc-500">
                          X360: {meta.xbox}
                        </div>
                      </button>
                    );
                  })}
                </div>
              )}

              {tab === "key" && (
                <div className="space-y-4">
                  <button
                    type="button"
                    onClick={() => setListeningKey((v) => !v)}
                    className={`flex w-full cursor-pointer items-center justify-center gap-2 rounded-xl border-2 border-dashed py-6 text-sm font-medium transition-all ${
                      listeningKey
                        ? "border-cyan-500 bg-cyan-500/10 text-cyan-700 animate-pulse dark:text-cyan-300"
                        : "border-slate-300 bg-slate-50 text-slate-700 hover:border-cyan-500/50 dark:border-zinc-700 dark:bg-zinc-950/60 dark:text-zinc-200"
                    }`}
                  >
                    <Keyboard className="h-5 w-5" />
                    {listeningKey ? t("binds.pressKeyPrompt") : t("binds.captureKey")}
                  </button>

                  {current && typeof current === "object" && "Key" in current && (
                    <div className="text-center text-xs text-slate-500 dark:text-zinc-400">
                      Actual:{" "}
                      <span className="font-mono font-semibold text-cyan-600 dark:text-cyan-400">
                        {formatScanCode(current.Key.scan_code, current.Key.extended)}
                      </span>
                    </div>
                  )}

                  <div>
                    <p className="mb-2 text-xs text-slate-500 dark:text-zinc-400">
                      {t("binds.selectKey")}
                    </p>
                    <div className="grid max-h-48 grid-cols-4 gap-1.5 overflow-y-auto pr-1 sm:grid-cols-6">
                      {SCAN_CODE_ENTRIES.map((entry) => (
                        <button
                          key={entry.code}
                          type="button"
                          onClick={() => {
                            onSelect({
                              Key: { scan_code: entry.scan_code, extended: entry.extended },
                            });
                            onClose();
                          }}
                          className="cursor-pointer rounded-lg border border-slate-200 bg-slate-50 px-2 py-1.5 text-center font-mono text-[11px] font-medium text-slate-700 transition-colors hover:border-cyan-500/50 hover:text-cyan-700 dark:border-zinc-800 dark:bg-zinc-950/60 dark:text-zinc-300 dark:hover:text-cyan-300"
                        >
                          {entry.label}
                        </button>
                      ))}
                    </div>
                  </div>
                </div>
              )}

              {tab === "mouse" && (
                <div className="grid grid-cols-2 gap-2.5 sm:grid-cols-3">
                  {MOUSE_BUTTONS.map((m) => (
                    <button
                      key={m}
                      type="button"
                      onClick={() => handleMouse(m)}
                      className="cursor-pointer rounded-xl border border-slate-200 bg-slate-50 px-4 py-3 text-sm font-medium text-slate-800 transition-all hover:border-cyan-500/50 hover:bg-cyan-500/10 dark:border-zinc-800 dark:bg-zinc-950/60 dark:text-zinc-200"
                    >
                      Mouse {m}
                    </button>
                  ))}
                </div>
              )}

              {tab === "macro" && (
                <div className="space-y-2">
                  {macros.length === 0 ? (
                    <p className="py-6 text-center text-xs text-slate-500 dark:text-zinc-400">
                      {t("binds.noMacros")}
                    </p>
                  ) : (
                    macros.map((m) => (
                      <button
                        key={m.id}
                        type="button"
                        onClick={() => {
                          onSelect({ Macro: { macro_id: m.id } });
                          onClose();
                        }}
                        className="flex w-full cursor-pointer items-center justify-between rounded-xl border border-slate-200 bg-slate-50 px-4 py-3 text-left text-sm transition-all hover:border-cyan-500/50 hover:bg-cyan-500/10 dark:border-zinc-800 dark:bg-zinc-950/60 dark:text-zinc-200"
                      >
                        <span className="font-medium">{m.name}</span>
                        <span className="rounded-md bg-slate-200 px-2 py-0.5 text-[10px] font-medium text-slate-700 dark:bg-zinc-800 dark:text-zinc-300">
                          {typeof m.mode === "string" ? m.mode : `Turbo ${m.mode.Turbo.hz} Hz`}
                        </span>
                      </button>
                    ))
                  )}
                </div>
              )}

              {tab === "disabled" && (
                <div className="flex flex-col items-center gap-3 py-6 text-center">
                  <p className="text-sm text-slate-600 dark:text-zinc-300">{t("binds.disabled")}</p>
                  <button
                    type="button"
                    onClick={() => {
                      onSelect("Disabled");
                      onClose();
                    }}
                    className="cursor-pointer rounded-xl bg-rose-600 px-4 py-2 text-xs font-semibold text-white hover:bg-rose-500"
                  >
                    {t("binds.disabled")}
                  </button>
                </div>
              )}
            </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
}
