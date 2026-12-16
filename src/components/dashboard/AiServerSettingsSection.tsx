import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { BrainCircuit, RefreshCw, ServerCog } from "lucide-react";
import {
  checkAiServerStatus,
  getAiServerConfig,
  isTauriRuntime,
  normalizeAppError,
  setAiServerConfig,
} from "@/lib/tauri";
import type { AiServerStatus } from "@/types/tracker";

export function AiServerSettingsSection({ compact = false }: { compact?: boolean }) {
  const { t } = useTranslation();
  const [url, setUrl] = useState("");
  const [hasToken, setHasToken] = useState(false);
  const [status, setStatus] = useState<AiServerStatus | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    void getAiServerConfig()
      .then((config) => {
        if (!config) return;
        setUrl(config.url);
        setHasToken(config.hasToken);
      })
      .catch((err) => setError(normalizeAppError(err).message));
  }, []);

  const handleSave = async () => {
    setBusy(true);
    setError(null);
    try {
      const config = await setAiServerConfig(url);
      if (config) {
        setUrl(config.url);
        setHasToken(config.hasToken);
      }
      setStatus(await checkAiServerStatus());
    } catch (err) {
      setError(normalizeAppError(err).message);
    } finally {
      setBusy(false);
    }
  };

  const handleTest = async () => {
    setBusy(true);
    setError(null);
    try {
      setStatus(await checkAiServerStatus());
    } catch (err) {
      setError(normalizeAppError(err).message);
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className={compact ? "space-y-2" : "space-y-3"}>
      {!compact && (
        <div className="flex items-center gap-2">
          <ServerCog className="h-4 w-4 text-accent-trick" />
          <h3 className="text-sm font-semibold text-text-primary">
            {t("settings.aiServer.title")}
          </h3>
        </div>
      )}
      <p className="text-[11px] leading-relaxed text-text-secondary">
        {t("settings.aiServer.hint")}
      </p>
      <div className="flex flex-wrap items-center gap-1.5">
        <input
          value={url}
          onChange={(event) => setUrl(event.target.value)}
          placeholder="http://127.0.0.1:8088"
          spellCheck={false}
          aria-label={t("settings.aiServer.url")}
          className="min-w-[180px] flex-1 rounded-lg border border-hairline bg-black/30 px-2 py-1 font-mono text-[11px] text-text-primary outline-none focus:border-accent-trick/60"
        />
        <button
          type="button"
          disabled={busy}
          onClick={() => void handleSave()}
          className="inline-flex items-center gap-1 rounded-lg border border-accent-trick/60 bg-accent-trick/10 px-2.5 py-1 text-[11px] text-text-primary hover:bg-accent-trick/20 disabled:opacity-50"
        >
          {t("settings.aiServer.save")}
        </button>
        <button
          type="button"
          disabled={busy}
          onClick={() => void handleTest()}
          className="inline-flex items-center gap-1 rounded-lg border border-hairline bg-card-bar px-2.5 py-1 text-[11px] text-text-secondary hover:text-text-primary disabled:opacity-50"
        >
          <RefreshCw className={`h-3 w-3 ${busy ? "animate-spin" : ""}`} />
          {t("settings.aiServer.test")}
        </button>
      </div>
      {hasToken && (
        <span className="inline-flex items-center gap-1 rounded-full bg-amber-400/10 px-2 py-0.5 text-[10px] text-amber-300">
          <BrainCircuit className="h-3 w-3" />
          {t("settings.aiServer.token")}
        </span>
      )}
      {error && <p className="text-[10px] text-red-300">{error}</p>}
      {status && (
        <div className="space-y-1 rounded-lg border border-hairline bg-black/20 p-2 text-[10px]">
          <div className="flex flex-wrap items-center gap-2 text-text-secondary">
            <span>
              {status.configured
                ? status.reachable
                  ? t("settings.aiServer.online")
                  : t("settings.aiServer.offline")
                : t("settings.aiServer.disabled")}
            </span>
            {status.latencyMs != null && <span>{status.latencyMs} ms</span>}
          </div>
          {status.error && <p className="break-words text-amber-300/90">{status.error}</p>}
          {status.sets.length > 0 && (
            <div className="flex flex-wrap gap-1">
              {status.sets.map((set) => (
                <span
                  key={set.setCode}
                  className="rounded bg-white/5 px-1.5 py-0.5 text-text-primary"
                  title={`draft:${set.hasDraftBot} deck:${set.hasDeckBuilder} synergy:${set.hasSynergyMatrix}`}
                >
                  {set.setCode}
                  {set.hasDraftBot ? "·D" : ""}
                  {set.hasDeckBuilder ? "·B" : ""}
                  {set.hasSynergyMatrix ? "·S" : ""}
                </span>
              ))}
            </div>
          )}
        </div>
      )}
    </div>
  );
}
