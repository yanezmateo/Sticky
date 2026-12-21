import { SlidersHorizontal, Sparkles } from "lucide-react";
import { useI18n } from "../i18n";
import type { UiMode } from "../types/protocol";

interface ModePickerModalProps {
  open: boolean;
  onSelectMode: (mode: UiMode, startTour: boolean) => void;
}

export function ModePickerModal({ open, onSelectMode }: ModePickerModalProps) {
  const { t } = useI18n();

  if (!open) return null;

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-zinc-950/75 p-4 backdrop-blur-xs"
      role="dialog"
      aria-modal="true"
      aria-label={t("mode.pickerTitle")}
    >
      <div className="max-h-[calc(100vh-32px)] w-full max-w-2xl overflow-y-auto rounded-3xl border border-cyan-500/35 bg-white p-6 text-slate-900 shadow-2xl sm:p-8 dark:border-cyan-400/25 dark:bg-zinc-900 dark:text-zinc-100">
        {/* Framed App-Styled Emblem */}
        <div className="mb-5 flex flex-col items-center text-center">
          <div className="mb-4 flex h-20 w-20 items-center justify-center rounded-2xl border border-cyan-400/50 bg-gradient-to-br from-cyan-500/20 via-sky-500/15 to-cyan-600/25 p-1.5 shadow-[0_0_24px_rgba(34,211,238,0.28)]">
            <img
              src="/no-da.jpg"
              alt=""
              className="h-full w-full rounded-xl border border-cyan-400/30 object-cover"
              draggable={false}
            />
          </div>
          <h2 className="text-xl font-bold tracking-tight text-slate-900 sm:text-2xl dark:text-zinc-100">
            {t("mode.pickerTitle")}
          </h2>
          <p className="mt-1.5 max-w-lg text-xs leading-relaxed text-slate-500 sm:text-sm dark:text-zinc-400">
            {t("mode.pickerSubtitle")}
          </p>
        </div>

        <div className="grid grid-cols-1 gap-3.5 sm:grid-cols-2">
          {/* Simple Mode */}
          <button
            type="button"
            onClick={() => onSelectMode("simple", true)}
            className="group flex cursor-pointer flex-col items-start justify-between rounded-2xl border border-cyan-500/35 bg-cyan-500/6 p-5 text-left transition-all hover:border-cyan-500 hover:bg-cyan-500/12 active:scale-[0.99] dark:border-cyan-400/30 dark:bg-cyan-400/6 dark:hover:bg-cyan-400/12"
          >
            <div className="space-y-2">
              <div className="flex h-10 w-10 items-center justify-center rounded-xl bg-cyan-500/15 text-cyan-700 dark:text-cyan-300">
                <Sparkles className="h-5 w-5" />
              </div>
              <div className="text-base font-bold text-slate-900 dark:text-zinc-100">
                {t("mode.simpleTitle")}
              </div>
              <p className="text-xs leading-relaxed text-slate-600 dark:text-zinc-300">
                {t("mode.simpleDesc")}
              </p>
            </div>
            <span className="mt-4 inline-flex w-full items-center justify-center rounded-xl bg-cyan-600 px-3.5 py-2 text-xs font-semibold text-white transition-colors group-hover:bg-cyan-500 dark:bg-cyan-500 dark:text-zinc-950">
              {t("mode.simpleCta")}
            </span>
          </button>

          {/* Advanced Mode */}
          <button
            type="button"
            onClick={() => onSelectMode("advanced", true)}
            className="group flex cursor-pointer flex-col items-start justify-between rounded-2xl border border-slate-200 bg-slate-50 p-5 text-left transition-all hover:border-cyan-500/50 hover:bg-slate-100/80 active:scale-[0.99] dark:border-zinc-700/80 dark:bg-zinc-950/60 dark:hover:border-cyan-400/40 dark:hover:bg-zinc-800/70"
          >
            <div className="space-y-2">
              <div className="flex h-10 w-10 items-center justify-center rounded-xl bg-slate-200 text-slate-700 dark:bg-zinc-800 dark:text-zinc-200">
                <SlidersHorizontal className="h-5 w-5" />
              </div>
              <div className="text-base font-bold text-slate-900 dark:text-zinc-100">
                {t("mode.advancedTitle")}
              </div>
              <p className="text-xs leading-relaxed text-slate-600 dark:text-zinc-300">
                {t("mode.advancedDesc")}
              </p>
            </div>
            <span className="mt-4 inline-flex w-full items-center justify-center rounded-xl border border-slate-300 bg-white px-3.5 py-2 text-xs font-semibold text-slate-800 transition-colors group-hover:border-cyan-500/50 group-hover:text-cyan-700 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-100 dark:group-hover:text-cyan-300">
              {t("mode.advancedCta")}
            </span>
          </button>
        </div>

        <div className="mt-4 flex flex-wrap items-center justify-between gap-2 border-t border-slate-200 pt-3.5 text-[11px] text-slate-500 dark:border-zinc-800 dark:text-zinc-400">
          <span>{t("mode.skipTourNote")}</span>
          <div className="flex items-center gap-3">
            <button
              type="button"
              onClick={() => onSelectMode("simple", false)}
              className="cursor-pointer font-medium hover:text-cyan-600 dark:hover:text-cyan-400"
            >
              {t("mode.simpleTitle")} ({t("tour.skip")})
            </button>
            <button
              type="button"
              onClick={() => onSelectMode("advanced", false)}
              className="cursor-pointer font-medium hover:text-cyan-600 dark:hover:text-cyan-400"
            >
              {t("mode.advancedTitle")} ({t("tour.skip")})
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
