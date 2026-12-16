import { useEffect } from "react";
import { useTranslation } from "react-i18next";
import { AlertOctagon } from "lucide-react";
import { getDisplayFrontName } from "@/components/card/colorStyle";
import { useOverlayMatchView } from "@/lib/overlayView";
import { useMatchStore } from "@/stores/matchStore";
import { useReplayStore } from "@/stores/replayStore";
import { useSettingsStore } from "@/stores/settingsStore";

export function BombAlertToast() {
  const { t } = useTranslation();
  const preferredArtLang = useSettingsStore((s) => s.preferredArtLang);
  const recentBombAlert = useOverlayMatchView().recentBombAlert;
  const isReplay = useReplayStore((s) => s.frame !== null);
  const dismissBombAlert = useMatchStore((s) => s.dismissBombAlert);

  useEffect(() => {
    // 回放中的炸弹提示只是历史帧快照，不得调用 live 的 dismiss（避免污染实时状态）。
    if (!recentBombAlert || isReplay) {
      return;
    }
    const timer = window.setTimeout(() => {
      dismissBombAlert();
    }, 3000);
    return () => window.clearTimeout(timer);
  }, [recentBombAlert, dismissBombAlert, isReplay]);

  if (!recentBombAlert) {
    return null;
  }

  const isS = recentBombAlert.tier === "S";
  const cardTitle = getDisplayFrontName(recentBombAlert.card, preferredArtLang);

  return (
    <div
      key={`${recentBombAlert.instanceId}-${recentBombAlert.threatScore}`}
      className={`pointer-events-none fixed left-1/2 top-4 z-30 w-[300px] -translate-x-1/2 overflow-hidden rounded-xl frosted-panel shadow-2xl transition duration-250 ease-hdt-ease ${
        isS ? "border-threat-S/80" : "border-threat-A/80"
      }`}
    >
      <div className="flex items-start gap-2.5 p-3">
        <div
          className={`flex h-7 w-7 shrink-0 items-center justify-center rounded-lg border text-xs font-bold ${
            isS
              ? "border-threat-S/60 bg-threat-S/20 text-threat-S"
              : "border-threat-A/60 bg-threat-A/20 text-threat-A"
          }`}
        >
          {recentBombAlert.tier}
        </div>
        <div className="min-w-0 flex-1 space-y-0.5">
          <div className="flex items-center justify-between gap-2">
            <span className="flex items-center gap-1 text-[10px] font-semibold uppercase tracking-wide text-text-secondary">
              <AlertOctagon className="h-3 w-3 text-threat-S" />
              {t("overlay.bombAlertTitle")}
            </span>
            <span className="text-[10px] font-semibold text-text-primary tabular-nums">
              {recentBombAlert.ptText} · {recentBombAlert.threatScore}
            </span>
          </div>
          <div className="truncate text-xs font-semibold text-text-primary">
            {cardTitle}
          </div>
          {recentBombAlert.reasons.length > 0 && (
            <div className="truncate text-[10px] text-text-secondary">
              {recentBombAlert.reasons.join(" · ")}
            </div>
          )}
        </div>
      </div>
      <div
        className={`h-0.5 w-full animate-toast-progress ${
          isS ? "bg-threat-S" : "bg-threat-A"
        }`}
      />
    </div>
  );
}
