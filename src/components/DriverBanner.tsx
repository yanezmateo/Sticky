import { useState } from "react";
import {
  AlertTriangle,
  CheckCircle2,
  Download,
  ExternalLink,
  Loader2,
  RefreshCw,
  ShieldAlert,
  X,
} from "lucide-react";
import { useI18n } from "../i18n";
import type {
  DriverFullStatus,
  DriverInstallProgress,
  DriverTarget,
} from "../types/protocol";

interface DriverBannerProps {
  status: DriverFullStatus | null;
  checking: boolean;
  installing: boolean;
  installProgress: DriverInstallProgress | null;
  installSuccessMsg: string | null;
  rebootRecommended: boolean;
  installError: string | null;
  onRecheck: () => void;
  onInstall: (target: DriverTarget) => void;
  onOpenExternal: (url: string) => void;
  onDismissMessage: () => void;
  onEmergencyUnhide: () => void;
}

export function DriverBanner({
  status,
  checking,
  installing,
  installProgress,
  installSuccessMsg,
  rebootRecommended,
  installError,
  onRecheck,
  onInstall,
  onOpenExternal,
  onDismissMessage,
  onEmergencyUnhide,
}: DriverBannerProps) {
  const { t } = useI18n();
  const [hidhideDismissed, setHidhideDismissed] = useState(false);

  if (!status) return null;

  const vigemMissing = !status.drivers.vigembus_installed || !status.drivers.vigembus_running;
  const hidhideMissing = !status.drivers.hidhide_installed && !hidhideDismissed;
  const dirtyPending = status.hidhide.dirty_session_pending;
  const bothMissing = vigemMissing && !status.drivers.hidhide_installed;

  const hasContent =
    vigemMissing ||
    hidhideMissing ||
    dirtyPending ||
    Boolean(installSuccessMsg) ||
    Boolean(installError) ||
    installing;

  if (!hasContent) return null;

  return (
    <div className="flex flex-col gap-2">
      {dirtyPending && (
        <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-rose-500/35 bg-rose-500/10 px-4 py-2.5 text-xs text-rose-700 dark:text-rose-300">
          <div className="flex items-start gap-2.5">
            <ShieldAlert className="mt-0.5 h-4 w-4 shrink-0" />
            <div>
              <div className="font-semibold">{t("drivers.dirtyTitle")}</div>
              <div className="opacity-90">{t("drivers.dirtyDesc")}</div>
            </div>
          </div>
          <button
            type="button"
            onClick={onEmergencyUnhide}
            className="cursor-pointer rounded-lg bg-rose-600 px-3 py-1.5 font-semibold text-white transition-colors hover:bg-rose-500 active:scale-[0.98]"
          >
            {t("drivers.restoreNow")}
          </button>
        </div>
      )}

      {installing && installProgress && (
        <div className="flex items-center gap-2.5 rounded-xl border border-cyan-500/35 bg-cyan-500/10 px-4 py-2.5 text-xs text-cyan-800 dark:text-cyan-200">
          <Loader2 className="h-4 w-4 shrink-0 animate-spin" />
          <span className="font-medium">{installProgress.message}</span>
        </div>
      )}

      {installSuccessMsg && !installing && (
        <div
          className={`flex flex-wrap items-center justify-between gap-3 rounded-xl border px-4 py-2.5 text-xs ${
            rebootRecommended
              ? "border-amber-500/35 bg-amber-500/10 text-amber-800 dark:text-amber-300"
              : "border-emerald-500/35 bg-emerald-500/10 text-emerald-700 dark:text-emerald-300"
          }`}
        >
          <div className="flex items-start gap-2.5">
            <CheckCircle2 className="mt-0.5 h-4 w-4 shrink-0" />
            <div>
              <div className="font-semibold">{installSuccessMsg}</div>
              {rebootRecommended && (
                <div className="opacity-90">{t("drivers.rebootHint")}</div>
              )}
            </div>
          </div>
          <button
            type="button"
            aria-label={t("drivers.dismiss")}
            onClick={onDismissMessage}
            className="cursor-pointer rounded-md p-1 opacity-70 hover:opacity-100"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      )}

      {installError && !installing && (
        <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-rose-500/35 bg-rose-500/10 px-4 py-2.5 text-xs text-rose-700 dark:text-rose-300">
          <div className="flex items-start gap-2.5">
            <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0" />
            <div>
              <div className="font-semibold">{t("drivers.installFailed")}</div>
              <div className="opacity-90">{installError}</div>
            </div>
          </div>
          <button
            type="button"
            aria-label={t("drivers.dismiss")}
            onClick={onDismissMessage}
            className="cursor-pointer rounded-md p-1 opacity-70 hover:opacity-100"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      )}

      {vigemMissing && (
        <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-amber-500/35 bg-amber-500/10 px-4 py-2.5 text-xs text-amber-800 dark:text-amber-300">
          <div className="flex items-start gap-2.5">
            <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0" />
            <div>
              <div className="font-semibold">{t("drivers.vigemMissingTitle")}</div>
              <div className="opacity-90">{t("drivers.vigemMissingDesc")}</div>
            </div>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <button
              type="button"
              disabled={installing}
              onClick={() => onInstall(bothMissing ? "all" : "vigembus")}
              className="inline-flex cursor-pointer items-center gap-1.5 rounded-lg bg-amber-600 px-3 py-1.5 font-semibold text-white transition-colors hover:bg-amber-500 active:scale-[0.98] disabled:cursor-not-allowed disabled:opacity-60"
            >
              {installing ? (
                <Loader2 className="h-3.5 w-3.5 animate-spin" />
              ) : (
                <Download className="h-3.5 w-3.5" />
              )}
              {installing
                ? t("drivers.installing")
                : bothMissing
                  ? t("drivers.installAll")
                  : t("drivers.installAuto")}
            </button>
            <button
              type="button"
              onClick={() => onOpenExternal(status.drivers.vigembus_url)}
              className="inline-flex cursor-pointer items-center gap-1 rounded-lg border border-amber-500/40 bg-white/70 px-2.5 py-1.5 font-medium text-amber-900 transition-colors hover:bg-white dark:bg-zinc-900/60 dark:text-amber-200 dark:hover:bg-zinc-900"
            >
              <ExternalLink className="h-3.5 w-3.5" />
              {t("drivers.openWeb")}
            </button>
            <button
              type="button"
              onClick={onRecheck}
              disabled={checking || installing}
              className="inline-flex cursor-pointer items-center gap-1 rounded-lg border border-amber-500/40 bg-white/70 px-2.5 py-1.5 font-medium text-amber-900 transition-colors hover:bg-white disabled:opacity-50 dark:bg-zinc-900/60 dark:text-amber-200 dark:hover:bg-zinc-900"
            >
              <RefreshCw className={`h-3.5 w-3.5 ${checking ? "animate-spin" : ""}`} />
              {t("drivers.recheck")}
            </button>
          </div>
        </div>
      )}

      {hidhideMissing && (
        <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-cyan-500/30 bg-cyan-500/8 px-4 py-2 text-xs text-cyan-800 dark:text-cyan-300">
          <div className="flex items-start gap-2.5">
            <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0" />
            <div>
              <div className="font-semibold">{t("drivers.hidhideMissingTitle")}</div>
              <div className="opacity-90">{t("drivers.hidhideMissingDesc")}</div>
            </div>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <button
              type="button"
              disabled={installing}
              onClick={() => onInstall(vigemMissing ? "all" : "hidhide")}
              className="inline-flex cursor-pointer items-center gap-1.5 rounded-lg bg-cyan-600 px-3 py-1.5 font-semibold text-white transition-colors hover:bg-cyan-500 active:scale-[0.98] disabled:cursor-not-allowed disabled:opacity-60 dark:bg-cyan-500 dark:text-zinc-950"
            >
              {installing ? (
                <Loader2 className="h-3.5 w-3.5 animate-spin" />
              ) : (
                <Download className="h-3.5 w-3.5" />
              )}
              {installing ? t("drivers.installing") : t("drivers.installAuto")}
            </button>
            <button
              type="button"
              onClick={() => onOpenExternal(status.drivers.hidhide_url)}
              className="inline-flex cursor-pointer items-center gap-1 rounded-lg border border-cyan-500/40 bg-cyan-500/15 px-2.5 py-1.5 font-medium transition-colors hover:bg-cyan-500/25"
            >
              <ExternalLink className="h-3 w-3" />
              {t("drivers.openWeb")}
            </button>
            <button
              type="button"
              onClick={onRecheck}
              disabled={checking || installing}
              className="inline-flex cursor-pointer items-center gap-1 rounded-lg border border-slate-300 bg-white/70 px-2.5 py-1.5 font-medium text-slate-700 hover:bg-white disabled:opacity-50 dark:border-zinc-700 dark:bg-zinc-900/60 dark:text-zinc-200"
            >
              <RefreshCw className={`h-3 w-3 ${checking ? "animate-spin" : ""}`} />
              {t("drivers.recheck")}
            </button>
            <button
              type="button"
              aria-label={t("drivers.dismiss")}
              onClick={() => setHidhideDismissed(true)}
              className="cursor-pointer rounded-md p-1 opacity-70 hover:opacity-100"
            >
              <X className="h-3.5 w-3.5" />
            </button>
          </div>
        </div>
      )}
    </div>
  );
}
