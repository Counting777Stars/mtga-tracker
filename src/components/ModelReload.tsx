import { useCallback, useEffect, useState } from "react";
import { RefreshCw } from "lucide-react";
import { useTranslation } from "react-i18next";
import { modelReloadStatus, onModelReload, reloadAIModels } from "@/lib/tauri";
import { clearExpiredReloadStatus, IDLE_RELOAD_STATUS, mergeReloadStatus } from "@/lib/modelReload";
import { useDraftStore } from "@/stores/draftStore";
import { isAiDraftSource } from "@/lib/draftHistoryMarks";
import { Hotzone } from "./overlay/Hotzone";

export function useModelReload() {
  const snapshot = useDraftStore((s) => s.liveSnapshot);
  const [status, setStatus] = useState(IDLE_RELOAD_STATUS);
  const [pending, setPending] = useState(false);

  const update = useCallback((next: Parameters<typeof mergeReloadStatus>[1]) => {
    setStatus((prev) => mergeReloadStatus(prev, next));
  }, []);

  useEffect(() => {
    let mounted = true;
    const stop = onModelReload((next) => {
      if (mounted) update(next);
    });
    void stop
      .then(() => modelReloadStatus())
      .then((next) => {
        if (mounted && next.phase === "busy") update(next);
      })
      .catch(() => undefined);
    return () => {
      mounted = false;
      void stop.then((fn) => fn()).catch(() => undefined);
    };
  }, [update]);

  useEffect(() => {
    if (status.phase === "busy" || status.phase === "idle") return;
    const timer = window.setTimeout(() => {
      setStatus((prev) => clearExpiredReloadStatus(prev, status.revision));
    }, 6000);
    return () => window.clearTimeout(timer);
  }, [status]);

  const busy = pending || status.phase === "busy";
  const version =
    snapshot?.active && isAiDraftSource(snapshot.ratingsSource)
      ? (snapshot.modelId ?? null)
      : null;

  const triggerReload = useCallback(async () => {
    setPending(true);
    try {
      update(await reloadAIModels());
    } catch {
      setStatus((prev) => ({ ...prev, phase: "failed" }));
    } finally {
      setPending(false);
    }
  }, [update]);

  return { active: Boolean(snapshot?.active), busy, status, version, triggerReload };
}

export function ModelReloadStatusStrip({
  status,
  busy,
  version,
}: {
  status: ReturnType<typeof useModelReload>["status"];
  busy: boolean;
  version: string | null;
}) {
  const { t } = useTranslation();
  const hasMessage = !busy && status.phase !== "idle";
  if (!version && !hasMessage) return null;
  return (
    <div className="space-y-0.5 px-0.5 text-[10px]">
      {version && (
        <div className="min-w-0 break-all text-text-secondary">{version}</div>
      )}
      {hasMessage && (
        <div role="status" className="text-text-primary">
          {t("reload." + status.phase)}
        </div>
      )}
    </div>
  );
}

export function ModelReload({ overlay = false }: { overlay?: boolean }) {
  const { t } = useTranslation();
  const { active, busy, status, version, triggerReload } = useModelReload();

  if (!active) return null;
  const button = (
    <button
      type="button"
      disabled={busy}
      data-no-drag
      onClick={() => void triggerReload()}
      className="inline-flex shrink-0 items-center gap-1 rounded-md border border-hairline px-2 py-1 text-accent-trick hover:bg-white/10 disabled:opacity-60"
    >
      <RefreshCw size={12} className={busy ? "animate-spin" : ""} />
      {t(busy ? "reload.busy" : "reload.action")}
    </button>
  );
  return (
    <div className={overlay ? "text-[10px]" : "text-xs"}>
      <div className="flex items-center gap-2">
        {overlay ? (
          <Hotzone id="draft-model-reload" className="shrink-0">
            {button}
          </Hotzone>
        ) : (
          button
        )}
        {version && (
          <span className="min-w-0 break-all text-text-secondary">{version}</span>
        )}
      </div>
      {!busy && status.phase !== "idle" && (
        <div role="status" className="mt-1 text-text-primary">
          {t("reload." + status.phase)}
        </div>
      )}
    </div>
  );
}
