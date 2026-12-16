import { useTranslation } from "react-i18next";
import { Eye, EyeOff, LayoutDashboard, Swords } from "lucide-react";
import { HealthCheckPanel } from "@/pages/HealthCheckPanel";
import { SyncPanel } from "@/pages/SyncPanel";
import { useLayoutStore } from "@/stores/layoutStore";
import { useMatchStore } from "@/stores/matchStore";
import type { AppError, DbStats, HealthCheckStatus } from "@/types/tracker";

import { CardBar } from "@/components/card/CardBar";
import { PreviewTarget } from "@/components/dashboard/DashboardPreview";
import { sortDeckEntries } from "@/lib/deckSort";

interface HomePageProps {
  tracker: boolean;
  health: HealthCheckStatus | null;
  dbStats: DbStats | null;
  onRefresh: () => void;
  onDbStatsChange: (stats: DbStats) => void;
  onErrorStateChange: (error: AppError | null) => void;
  overlayOpen: boolean;
  onToggleOverlay: () => void | Promise<void>;
  onEnsureOverlayOpen: () => void | Promise<void>;
}

export function HomePage({
  tracker,
  health,
  dbStats,
  onRefresh,
  onDbStatsChange,
  onErrorStateChange,
  overlayOpen,
  onToggleOverlay,
  onEnsureOverlayOpen,
}: HomePageProps) {
  const { t } = useTranslation();
  const match = useMatchStore((s) => s.matchState);
  const liveSnapshot = useMatchStore((s) => s.liveSnapshot);
  const setEditMode = useLayoutStore((s) => s.setEditMode);

  const live = useMatchStore((s) => s.dataMode === "live");
  const handleCalibration = () => {
    onEnsureOverlayOpen();
    setEditMode(true, true);
  };

  return (
    <div className="space-y-6">
      {tracker ? <section className="rounded-xl border border-hairline bg-surface/70 p-4">
        <div className="mb-3 flex items-center justify-between">
          <h2 className="flex items-center gap-2 text-sm font-semibold text-text-primary">
            <Swords className="h-4 w-4 text-accent-trick" />
            {t("home.matchTitle")}
          </h2>
          <span className="text-xs text-text-secondary">
            {t("home.localOnly")}
          </span>
        </div>
        {live && match.inMatch ? (
          <div className="grid gap-3 text-xs text-text-secondary sm:grid-cols-4">
            <div>
              <div className="text-[11px]">{t("home.turn")}</div>
              <div className="text-base font-semibold tabular-nums text-text-primary">
                {match.turnNumber}
              </div>
            </div>
            <div>
              <div className="text-[11px]">{t("home.opponent")}</div>
              <div className="truncate text-base font-semibold text-text-primary">
                {liveSnapshot?.opponentName || "—"}
              </div>
            </div>
            <div>
              <div className="text-[11px]">{t("home.library")}</div>
              <div className="text-base font-semibold tabular-nums text-text-primary">
                {match.playerLibraryCount}
              </div>
            </div>
            <div>
              <div className="text-[11px]">{t("home.format")}</div>
              <div className="truncate text-base font-semibold text-text-primary">
                {match.formatLabel}
              </div>
            </div>
          </div>
        ) : (
          <p className="text-xs text-text-secondary">{t("home.noMatch")}</p>
        )}
        {live && match.inMatch && <div className="mt-4 grid gap-4 lg:grid-cols-2">
          {[sortDeckEntries(match.playerDeck), sortDeckEntries(match.opponentPlayed)].map((rows,i) =>
            <section key={i} className="min-w-0 space-y-1">
              <h3 className="mb-2 text-sm">{t(i ? "overlay.opponentDeckTitle" : "overlay.playerDeckTitle")}</h3>
              {rows.map(({card,remainingCount,initialCount},index) =>
                <PreviewTarget key={index} card={card}>
                  <CardBar card={card} context="match" hoverId={`status-${i}-${index}`}
                    rightText={i ? undefined : `×${remainingCount}/${initialCount}`} />
                </PreviewTarget>)}
            </section>)}
        </div>}
        <div className="mt-4 flex flex-wrap items-center gap-2">
          <button
            type="button"
            onClick={() => void onToggleOverlay()}
            className="inline-flex items-center gap-1.5 rounded-lg border border-hairline bg-card-bar px-3 py-1.5 text-xs text-text-primary hover:border-white/20"
          >
            {overlayOpen ? (
              <EyeOff className="h-3.5 w-3.5 text-accent-trick" />
            ) : (
              <Eye className="h-3.5 w-3.5 text-accent-trick" />
            )}
            {overlayOpen ? t("home.hideOverlay") : t("home.showOverlay")}
          </button>
          <button
            type="button"
            onClick={handleCalibration}
            className="inline-flex items-center gap-1.5 rounded-lg bg-accent-pro/90 px-3 py-1.5 text-xs font-semibold text-black hover:brightness-110"
          >
            <LayoutDashboard className="h-3.5 w-3.5" />
            {t("home.calibration")}
          </button>
        </div>
      </section> : <details className="rounded-xl border border-hairline bg-surface p-4">
      <summary className="cursor-pointer text-sm font-semibold">{t("playerHub.log")}
        <span className="ml-4 text-xs font-normal text-text-secondary">
          {t(health?.detailedLogsEnabled ? "playerHub.logOk" : "playerHub.logWait")}
        </span>
      </summary>
      <div className="mt-4 grid grid-cols-1 gap-6 lg:grid-cols-2">
        <HealthCheckPanel health={health} onRefresh={onRefresh} />
        <SyncPanel
          dbStats={dbStats}
          onDbStatsChange={onDbStatsChange}
          onErrorStateChange={onErrorStateChange}
        />
      </div>

      </details>}
    </div>
  );
}
