import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { open } from "@tauri-apps/plugin-dialog";

import {
  onReplayControl,
  onReplayForceStop,
  onReplayFrame,
  replayArchiveOverview,
  replayClearArchive,
  replayControlState,
  replayCurrentFrame,
  replayDeleteEntry,
  replayGetSettings,
  replayImportLog,
  replayOpenArchiveDir,
  replayPause,
  replayPlay,
  replaySaveSettings,
  replaySeek,
  replaySetSpeed,
  replaySetSyncOverlay,
  replayStartArchive,
  replayStartImport,
  replayStep,
  replayStop,
} from "@/lib/tauri";
import { collectSnapshotArenaIds, useMatchStore } from "@/stores/matchStore";
import { computeHandDelta } from "@/lib/replayHandDelta";
import type {
  ReplayArchiveOverview,
  ReplayArchiveSettings,
  ReplayControl,
  ReplayFrame,
  ReplayFrameSummary,
  ReplayImportOverview,
} from "@/types/tracker";

export interface ReplayPanelModel {
  overview: ReplayArchiveOverview | null;
  settings: ReplayArchiveSettings | null;
  importInfo: ReplayImportOverview | null;
  frames: ReplayFrameSummary[];
  control: ReplayControl | null;
  frame: ReplayFrame | null;
  settingsOpen: boolean;
  loading: boolean;
  notice: string | null;
  error: string | null;
  frameTotal: number;
  frameIndex: number;
  playing: boolean;
  active: boolean;
  syncOverlay: boolean;
  handDelta: ReturnType<typeof computeHandDelta>;
  setSettings: (settings: ReplayArchiveSettings) => void;
  setSettingsOpen: (open: boolean) => void;
  refresh: () => Promise<void>;
  startArchive: (fileName: string) => Promise<void>;
  startImport: (matchIndex: number) => Promise<void>;
  chooseLog: () => Promise<void>;
  chooseArchiveDir: () => Promise<void>;
  saveSettings: () => Promise<void>;
  useDefaultDir: () => Promise<void>;
  clearArchive: () => Promise<void>;
  deleteEntry: (fileName: string) => Promise<void>;
  openDir: () => Promise<void>;
  jumpTurn: (direction: 1 | -1) => void;
  play: () => void;
  pause: () => void;
  step: (delta: number) => void;
  seek: (index: number) => void;
  setSpeed: (speed: number) => void;
  setSyncOverlay: (enabled: boolean) => void;
  stop: () => void;
}

/** Issue #82 PR 82-2：ReplayPanel 的状态/副作用（拆出以控制 TSX 行数）。 */
export function useReplayPanel(
  onEnsureOverlayOpen: () => void | Promise<void>
): ReplayPanelModel {
  const { t } = useTranslation();
  const [overview, setOverview] = useState<ReplayArchiveOverview | null>(null);
  const [settings, setSettings] = useState<ReplayArchiveSettings | null>(null);
  const [importInfo, setImportInfo] = useState<ReplayImportOverview | null>(
    null
  );
  const [frames, setFrames] = useState<ReplayFrameSummary[]>([]);
  const [control, setControl] = useState<ReplayControl | null>(null);
  const [frame, setFrame] = useState<ReplayFrame | null>(null);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [loading, setLoading] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const previousSnapshotRef = useRef<ReplayFrame["snapshot"] | null>(null);
  const frameRef = useRef<ReplayFrame | null>(null);

  const refresh = useCallback(async () => {
    try {
      const [nextOverview, nextSettings, state] = await Promise.all([
        replayArchiveOverview(),
        replayGetSettings(),
        replayControlState(),
      ]);
      setOverview(nextOverview);
      setSettings(nextSettings);
      setControl(state);
      if (state.active) {
        const current = await replayCurrentFrame();
        setFrame(current);
        frameRef.current = current;
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  }, []);

  useEffect(() => {
    void refresh();
    const unlistenFrames = onReplayFrame((next) => {
      previousSnapshotRef.current = frameRef.current?.snapshot ?? null;
      frameRef.current = next;
      setFrame(next);
      useMatchStore
        .getState()
        .ensureCards(collectSnapshotArenaIds(next.snapshot));
    });
    const unlistenControl = onReplayControl((next) => {
      setControl(next);
      if (!next.active) {
        setFrame(null);
        frameRef.current = null;
        setFrames([]);
        previousSnapshotRef.current = null;
      }
    });
    const unlistenForceStop = onReplayForceStop(() => {
      setNotice(t("devtools.replay.stopForced"));
      setFrame(null);
      frameRef.current = null;
      setFrames([]);
      setControl(null);
      previousSnapshotRef.current = null;
    });
    return () => {
      void unlistenFrames.then((unlisten) => unlisten());
      void unlistenControl.then((unlisten) => unlisten());
      void unlistenForceStop.then((unlisten) => unlisten());
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const run = async (task: () => Promise<unknown>) => {
    setError(null);
    setNotice(null);
    setLoading(true);
    try {
      await task();
      await refresh();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  };

  const applyStart = (result: Awaited<ReturnType<typeof replayStartArchive>>) => {
    setFrames(result.frames);
    setControl((current) => ({
      active: true,
      playing: false,
      frameIndex: 0,
      frameTotal: result.frames.length,
      speed: 1,
      source: result.source,
      matchLabel: result.matchLabel,
      syncOverlay: current?.syncOverlay ?? true,
    }));
  };

  const startArchive = (fileName: string) =>
    run(async () => {
      await onEnsureOverlayOpen();
      applyStart(await replayStartArchive(fileName));
    });

  const startImport = (matchIndex: number) =>
    run(async () => {
      if (!importInfo) {
        return;
      }
      await onEnsureOverlayOpen();
      applyStart(await replayStartImport(importInfo.source, matchIndex));
    });

  const chooseLog = () =>
    run(async () => {
      const selected = await open({
        multiple: false,
        directory: false,
        filters: [{ name: "Player.log", extensions: ["log", "txt"] }],
      });
      if (typeof selected !== "string") {
        return;
      }
      setImportInfo(await replayImportLog(selected));
    });

  const chooseArchiveDir = () =>
    run(async () => {
      const selected = await open({ directory: true, multiple: false });
      if (typeof selected !== "string") {
        return;
      }
      const current = settings ?? (await replayGetSettings());
      const saved = await replaySaveSettings({
        ...current,
        archiveDir: selected,
      });
      setSettings(saved);
      setNotice(t("devtools.replay.saveOk"));
    });

  const saveSettings = () =>
    run(async () => {
      if (!settings) {
        return;
      }
      setSettings(await replaySaveSettings(settings));
      setNotice(t("devtools.replay.saveOk"));
    });

  const useDefaultDir = () =>
    run(async () => {
      const current = settings ?? (await replayGetSettings());
      setSettings(
        await replaySaveSettings({ ...current, archiveDir: null })
      );
    });

  const clearArchive = () =>
    run(async () => {
      if (window.confirm(t("devtools.replay.clearConfirm"))) {
        setOverview(await replayClearArchive());
      }
    });

  const deleteEntry = (fileName: string) =>
    run(async () => {
      setOverview(await replayDeleteEntry(fileName));
    });

  const openDir = () =>
    run(async () => {
      await replayOpenArchiveDir();
    });

  const frameTotal = control?.frameTotal ?? frames.length;
  const frameIndex = control?.frameIndex ?? frame?.frameIndex ?? 0;
  const playing = control?.playing === true;
  const active = control?.active === true || frame !== null;
  const syncOverlay = control?.syncOverlay ?? true;

  const handDelta = useMemo(
    () => computeHandDelta(previousSnapshotRef.current, frame?.snapshot),
    [frame]
  );

  const jumpTurn = (direction: 1 | -1) => {
    if (frames.length === 0) {
      return;
    }
    const currentTurn = frame?.turn ?? frames[frameIndex]?.turn ?? 0;
    if (direction > 0) {
      const next = frames.findIndex(
        (item, index) => index > frameIndex && item.turn > currentTurn
      );
      void replaySeek(next >= 0 ? next : frames.length - 1);
      return;
    }
    for (let index = frameIndex - 1; index >= 0; index -= 1) {
      if (frames[index].turn < currentTurn) {
        void replaySeek(index);
        return;
      }
    }
    void replaySeek(0);
  };

  useEffect(() => {
    const handleKey = (event: KeyboardEvent) => {
      const target = event.target as HTMLElement | null;
      if (target?.closest("input, select, textarea") || !active) {
        return;
      }
      if (event.key === "ArrowLeft") {
        event.preventDefault();
        void replayStep(event.shiftKey ? -10 : -1);
      } else if (event.key === "ArrowRight") {
        event.preventDefault();
        void replayStep(event.shiftKey ? 10 : 1);
      } else if (event.key === " ") {
        event.preventDefault();
        void (playing ? replayPause() : replayPlay());
      } else if (event.key === "Escape") {
        void replayStop();
      }
    };
    window.addEventListener("keydown", handleKey);
    return () => window.removeEventListener("keydown", handleKey);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [active, playing]);

  return {
    overview,
    settings,
    importInfo,
    frames,
    control,
    frame,
    settingsOpen,
    loading,
    notice,
    error,
    frameTotal,
    frameIndex,
    playing,
    active,
    syncOverlay,
    handDelta,
    setSettings,
    setSettingsOpen,
    refresh,
    startArchive,
    startImport,
    chooseLog,
    chooseArchiveDir,
    saveSettings,
    useDefaultDir,
    clearArchive,
    deleteEntry,
    openDir,
    jumpTurn,
    play: () => void replayPlay(),
    pause: () => void replayPause(),
    step: (delta) => void replayStep(delta),
    seek: (index) => void replaySeek(index),
    setSpeed: (speed) => void replaySetSpeed(speed),
    setSyncOverlay: (enabled) => void replaySetSyncOverlay(enabled),
    stop: () => void replayStop(),
  };
}
