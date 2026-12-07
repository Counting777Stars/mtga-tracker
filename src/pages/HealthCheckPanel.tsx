import { Activity, RefreshCw } from "lucide-react";
import { useTranslation } from "react-i18next";
import { StatusRow } from "@/components/dashboard/StatusRow";
import type { HealthCheckStatus } from "@/types/tracker";

export interface HealthCheckPanelProps {
  health: HealthCheckStatus | null;
  onRefresh: () => void | Promise<void>;
}

export function HealthCheckPanel({ health, onRefresh }: HealthCheckPanelProps) {
  const { t } = useTranslation();

  return (
    <section className="rounded-xl border border-hairline bg-surface p-4 space-y-4">
      <div className="flex items-center justify-between">
        <div className="flex items-center gap-2">
          <Activity className="h-4 w-4 text-accent-picked" />
          <h2 className="text-sm font-semibold">{t("health.title")}</h2>
        </div>
        <button
          type="button"
          onClick={() => void onRefresh()}
          className="flex items-center gap-1.5 rounded-lg border border-hairline bg-card-bar px-2.5 py-1 text-xs text-text-secondary transition duration-180 ease-hdt-ease hover:text-text-primary"
        >
          <RefreshCw className="h-3 w-3" />
          <span>{t("health.recheck")}</span>
        </button>
      </div>

      {health && (
        <div className="space-y-2 text-xs">
          <StatusRow
            label={t("health.mtgaInstall")}
            ok={health.mtgaInstalledDetected}
            value={
              health.mtgaInstalledDetected
                ? t("health.ok")
                : t("health.missing")
            }
          />
          <StatusRow
            label={t("health.mtgaDbPath")}
            ok={Boolean(health.mtgaCardDbPath)}
            value={health.mtgaCardDbPath ?? t("health.missing")}
            mono
          />
          <StatusRow
            label={t("health.bepinex")}
            ok={health.bepinexDetected}
            neutral={!health.bepinexDetected}
            value={
              health.bepinexDetected
                ? t("health.detected")
                : t("health.notDetected")
            }
          />
          <StatusRow
            label={t("health.playerLog")}
            ok={health.playerLogFound}
            value={
              health.playerLogFound ? t("health.ok") : t("health.missing")
            }
          />
          <StatusRow
            label={t("health.detailedLogs")}
            ok={health.detailedLogsEnabled}
            value={
              health.detailedLogsEnabled
                ? t("health.enabled")
                : t("health.disabled")
            }
          />
        </div>
      )}
    </section>
  );
}
