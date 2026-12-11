import { useState } from "react";
import { useTranslation } from "react-i18next";
import { open } from "@tauri-apps/plugin-dialog";
import { previewDraftLogReplay, isTauriRuntime } from "@/lib/tauri";
import type { DraftReplaySummary } from "@/types/tracker";

/**
 * Issue #79：调试台「轮抓日志回放诊断」。
 * 选择本地 Player.log / fixture → 临时内存 DB 双回放 → 脱敏摘要（不写正式 DB）。
 */
export function DraftReplayDiagnostics() {
  const { t } = useTranslation();
  const [loading, setLoading] = useState(false);
  const [summary, setSummary] = useState<DraftReplaySummary | null>(null);
  const [error, setError] = useState<string | null>(null);

  const handleChoose = async () => {
    if (!isTauriRuntime()) {
      setError("仅 Tauri 桌面环境可用");
      return;
    }
    setError(null);
    try {
      const selected = await open({
        multiple: false,
        directory: false,
        filters: [{ name: "Player.log / fixture", extensions: ["log", "txt"] }],
      });
      if (typeof selected !== "string") {
        return;
      }
      setLoading(true);
      const result = await previewDraftLogReplay(selected);
      setSummary(result);
    } catch (err) {
      setSummary(null);
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  };

  return (
    <section className="mt-4 space-y-2 rounded-xl border border-hairline bg-surface/70 p-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <h3 className="text-sm font-semibold text-text-primary">
            {t("devtools.draftReplay.title")}
          </h3>
          <p className="text-[11px] text-text-secondary">
            {t("devtools.draftReplay.hint")}
          </p>
        </div>
        <button
          type="button"
          disabled={loading}
          onClick={() => void handleChoose()}
          className="rounded-lg border border-hairline bg-card-bar px-3 py-1.5 text-xs text-text-primary transition-colors hover:border-accent-trick/40 disabled:opacity-50"
        >
          {loading ? t("devtools.draftReplay.loading") : t("devtools.draftReplay.choose")}
        </button>
      </div>

      {error && <p className="text-xs text-threat-A">{error}</p>}

      {summary && (
        <div className="space-y-2 text-xs text-text-secondary tabular-nums">
          <div className="flex flex-wrap gap-x-4 gap-y-1">
            <span>
              {t("devtools.draftReplay.sessions", {
                count: summary.sessions.length,
              })}
            </span>
            <span>
              {t("devtools.draftReplay.idempotent", {
                ok: summary.idempotentOk ? "OK" : "FAIL",
              })}
            </span>
            <span>
              {t("devtools.draftReplay.official", {
                sessions: summary.officialSessionCount,
                picks: summary.officialPickCount,
              })}
            </span>
            <span>lines {summary.lineCount}</span>
          </div>
          {summary.noDraftSessions ? (
            <p className="text-threat-A">{t("devtools.draftReplay.none")}</p>
          ) : (
            <div className="space-y-1">
              {summary.sessions.map((session, index) => (
                <div
                  key={`${session.eventName}-${session.setCode}-${index}`}
                  className="rounded-lg border border-hairline bg-card-bar/50 px-2 py-1.5"
                >
                  <div className="font-medium text-text-primary">
                    {session.eventName} · {session.setCode} · {session.draftType}
                  </div>
                  <div>
                    {t("devtools.draftReplay.sessionStats", {
                      picks: session.pickCount,
                      pool: session.poolCount,
                    })}
                  </div>
                  {session.samplePicks.length > 0 && (
                    <div className="text-[10px] text-text-secondary">
                      {session.samplePicks
                        .map(
                          (pick) =>
                            `P${pick.packNumber}P${pick.pickNumber} → ${pick.pickedArenaId}`
                        )
                        .join("  ·  ")}
                    </div>
                  )}
                </div>
              ))}
            </div>
          )}
        </div>
      )}
    </section>
  );
}
