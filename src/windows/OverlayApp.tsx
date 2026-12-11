import { useEffect, useMemo, useRef, useState, type CSSProperties } from "react";
import { useTranslation } from "react-i18next";
import { CardHoverPreview } from "@/components/card/CardHoverPreview";
import { BombAlertToast } from "@/components/overlay/BombAlertToast";
import { DraftBriefPanel } from "@/components/overlay/DraftBriefPanel";
import { DraftCardOverlays } from "@/components/overlay/DraftCardOverlays";
import { EditPlaceholderPanel } from "@/components/overlay/EditPlaceholderPanel";
import { HotzoneDebugLayer } from "@/components/overlay/HotzoneDebugLayer";

// Batch 1：热区调试层默认关闭；dev 构建下执行
// `localStorage.setItem("mtga.debugHotzones", "1")` 或加 ?debugHotzones=1 才显示。
const DEV_BUILD =
  (import.meta as unknown as { env?: { DEV?: boolean } }).env?.DEV === true;
const DEBUG_HOTZONES_ENABLED = (() => {
  if (typeof window === "undefined") {
    return false;
  }
  try {
    if (window.localStorage.getItem("mtga.debugHotzones") === "1") {
      return true;
    }
  } catch {
    // ignore storage access failures
  }
  return new URLSearchParams(window.location.search).has("debugHotzones");
})();
import { OpponentPanel } from "@/components/overlay/OpponentPanel";
import { PlayerDeckPanel } from "@/components/overlay/PlayerDeckPanel";
import { ReplayStatusCapsule } from "@/components/overlay/ReplayStatusCapsule";
import { WaitingStatusCapsule } from "@/components/overlay/WaitingStatusCapsule";
import {
  getLiveMatchSnapshot,
  isTauriRuntime,
  onAppPreferencesChanged,
  onAppearanceChanged,
  onCalibrationState,
  onCardsImagesHydrated,
  onCardsRatingsSynced,
  onRetryMissingCardImages,
  onCursorPos,
  onDraftCalibrationSaved,
  onEditModeChanged,
  onGameRect,
  onLayoutSaved,
  onMatchUpdate,
  onMockControl,
  onVisibilityChanged,
  requestOverlayMatchAutoshow,
} from "@/lib/tauri";
import { overlayAppearanceCssVars } from "@/lib/overlayAppearance";
import { useReplayOverlayBridge } from "@/lib/useReplayOverlayBridge";
import { buildScenarioSnapshot } from "@/mock/matchScenarios";
import { useAppearanceStore } from "@/stores/appearanceStore";
import { useDraftStore } from "@/stores/draftStore";
import { hitTestHoverAtPoint, useHoverStore } from "@/stores/hoverStore";
import {
  computeSafe16By9Viewport,
  useLayoutStore,
} from "@/stores/layoutStore";
import {
  collectSnapshotArenaIds,
  useMatchStore,
} from "@/stores/matchStore";
import { useReplayStore } from "@/stores/replayStore";
import { useSettingsStore } from "@/stores/settingsStore";
import type { CalibrationState } from "@/types/tracker";

export function OverlayApp() {
  const { t } = useTranslation();
  const isEditMode = useLayoutStore((s) => s.isEditMode);
  const [calibration, setCalibration] = useState<CalibrationState | null>(null);
  const activeScene = useLayoutStore((s) => s.activeScene);
  const previewBackdrop = useLayoutStore((s) => s.previewBackdrop);
  const gameRect = useLayoutStore((s) => s.gameRect);
  const setEditMode = useLayoutStore((s) => s.setEditMode);
  const setActiveScene = useLayoutStore((s) => s.setActiveScene);
  const setPreviewBackdrop = useLayoutStore((s) => s.setPreviewBackdrop);
  const setGameRect = useLayoutStore((s) => s.setGameRect);
  const hydrateLayoutFromBackend = useLayoutStore(
    (s) => s.hydrateLayoutFromBackend
  );
  const applyDraftCalibrationFromEvent = useLayoutStore(
    (s) => s.applyDraftCalibrationFromEvent
  );
  const applyOverlayLayoutFromEvent = useLayoutStore(
    (s) => s.applyOverlayLayoutFromEvent
  );
  const preferredArtLang = useSettingsStore((s) => s.preferredArtLang);
  const prefsHydrated = useSettingsStore((s) => s.hydrated);
  const hydratePreferences = useSettingsStore((s) => s.hydratePreferences);
  const applyPreferencesFromEvent = useSettingsStore(
    (s) => s.applyPreferencesFromEvent
  );
  const appearance = useAppearanceStore((s) => s.appearance);
  const hydrateAppearance = useAppearanceStore((s) => s.hydrateAppearance);
  const applyAppearanceFromEvent = useAppearanceStore(
    (s) => s.applyAppearanceFromEvent
  );
  const appearanceStyle = useMemo(
    () => overlayAppearanceCssVars(appearance) as CSSProperties,
    [appearance]
  );
  const dataMode = useMatchStore((s) => s.dataMode);
  const liveSnapshot = useMatchStore((s) => s.liveSnapshot);
  const hydratedArtLangRef = useRef<"zh" | "en" | null>(null);
  // Issue #65 PR-B：每个 match_id 只请求一次自动唤醒（后端再判手动隐藏/编辑态/前台）。
  const autoShowMatchRef = useRef<string | null>(null);
  // Issue #82 PR 82-2：回放帧存在时面板改读回放快照（live store 不被污染）。
  const replayFrame = useReplayStore((s) => s.frame);
  // 回放事件桥独立成 Hook，控制本文件体积。
  useReplayOverlayBridge();

  // Phase 3d-3：外观（app_settings.overlay_appearance）水合 + 跨窗口实时同步。
  useEffect(() => {
    void hydrateAppearance();
    const listener = onAppearanceChanged((payload) =>
      applyAppearanceFromEvent(payload)
    );
    return () => {
      void listener.then((unlisten) => unlisten());
    };
  }, [hydrateAppearance, applyAppearanceFromEvent]);

  useEffect(() => {
    document.documentElement.classList.add("overlay-window");
    document.body.classList.add("overlay-window");

    // Optional URL query flags for direct browser preview (e.g. ?window=overlay&mock=draft&backdrop=1)
    const params = new URLSearchParams(window.location.search);
    const mockParam = params.get("mock");
    if (mockParam === "draft" || mockParam === "match") {
      setActiveScene(mockParam);
    }
    const backdropParam = params.get("backdrop");
    if (backdropParam === "0" || backdropParam === "1") {
      setPreviewBackdrop(backdropParam === "1");
    }

    void hydrateLayoutFromBackend();
    void hydratePreferences();

    return () => {
      document.documentElement.classList.remove("overlay-window");
      document.body.classList.remove("overlay-window");
    };
  }, [
    hydrateLayoutFromBackend,
    hydratePreferences,
    setActiveScene,
    setPreviewBackdrop,
  ]);

  useEffect(() => {
    if (!prefsHydrated) {
      return;
    }
    // 界面语言（locale）变化不在此依赖内：切 locale 绝不触发任何卡图请求。
    // #49：仅在真正需要时水合——隐藏悬浮窗启动不再无脑拉 draft/match mock 卡图。
    if (activeScene === "draft") {
      void useDraftStore.getState().hydrateMockCards(preferredArtLang);
    }
    if (hydratedArtLangRef.current === null) {
      hydratedArtLangRef.current = preferredArtLang;
      if (dataMode === "mock") {
        void useMatchStore.getState().hydrateMockCards(preferredArtLang);
      }
      return;
    }
    if (hydratedArtLangRef.current === preferredArtLang) {
      return;
    }
    // 卡牌语言切换：对当前对局已见 id 只重取一次（不涉及 locale）。
    hydratedArtLangRef.current = preferredArtLang;
    if (dataMode === "mock") {
      void useMatchStore.getState().hydrateMockCards(preferredArtLang);
    }
    void useMatchStore.getState().refreshCardsForLang(preferredArtLang);
  }, [prefsHydrated, preferredArtLang, activeScene, dataMode]);

  useEffect(() => {
    const syncLocalViewport = () => {
      const w = window.innerWidth || 1280;
      const h = window.innerHeight || 720;
      setGameRect({
        x: 0,
        y: 0,
        width: w,
        height: h,
        safeViewport: computeSafe16By9Viewport({ x: 0, y: 0, width: w, height: h }),
        scaleFactor: window.devicePixelRatio || 1,
        focused: true,
      });
    };

    const unlistenPromises = [
      onGameRect((ev) => setGameRect(ev)),
      onCursorPos((ev) => {
        if (ev.visible) {
          hitTestHoverAtPoint(ev.x, ev.y);
        } else {
          useHoverStore.getState().clearHoverSession();
        }
      }),
      onEditModeChanged((ev) => {
        const wasEdit = useLayoutStore.getState().isEditMode;
        if (wasEdit && !ev.isEditMode) {
          void useLayoutStore.getState().persistAllLayout();
        }
        setEditMode(ev.isEditMode, false);
      }),
      onDraftCalibrationSaved((cal) => applyDraftCalibrationFromEvent(cal)),
      onLayoutSaved((layout) => applyOverlayLayoutFromEvent(layout)),
      onAppPreferencesChanged((prefs) => applyPreferencesFromEvent(prefs)),
      onMatchUpdate((snapshot) => {
        const store = useMatchStore.getState();
        store.applyMatchUpdate(snapshot);
        store.ensureCards(collectSnapshotArenaIds(snapshot));
        if (
          snapshot.inMatch &&
          snapshot.matchId &&
          snapshot.matchId !== autoShowMatchRef.current
        ) {
          autoShowMatchRef.current = snapshot.matchId;
          if (useSettingsStore.getState().autoShowOnMatch) {
            void requestOverlayMatchAutoshow(snapshot.matchId).catch(
              () => undefined
            );
          }
        }
      }),
      onCardsImagesHydrated((items) => {
        useMatchStore.getState().hydrateCards(items);
      }),
      onCardsRatingsSynced((setCode) => {
        void useMatchStore.getState().refreshRatingsForSet(setCode);
      }),
      onRetryMissingCardImages(() => {
        // Issue #57：Dashboard 跨窗口触发；在 Overlay 自己的 store 里读取真实 cardCache。
        void useMatchStore.getState().retryMissingImages();
      }),
      onCalibrationState((state) => setCalibration(state)),
      onVisibilityChanged((ev) => {
        if (!ev.visible) {
          useHoverStore.getState().clearHoverSession();
        }
      }),
      onMockControl((ev) => {
        if (ev.action === "set_scene" && ev.scene) {
          setActiveScene(ev.scene);
          // Mock 对局场景：Overlay 自身也要切到 mock 模式并水合 Mock 卡牌，
          // 否则无真实对局时仍停留在 live 等待态、面板不渲染（PR #27 P1）。
          if (ev.scene === "match") {
            useMatchStore.getState().setDataMode("mock");
            void useMatchStore
              .getState()
              .hydrateMockCards(useSettingsStore.getState().preferredArtLang);
          } else if (ev.scene === "draft") {
            // #49：切到轮抓场景时才水合 draft mock 卡牌。
            void useDraftStore
              .getState()
              .hydrateMockCards(useSettingsStore.getState().preferredArtLang);
          }
        } else if (ev.action === "set_layout_mode" && ev.layoutMode) {
          applyDraftCalibrationFromEvent({
            ...useLayoutStore.getState().draftCalibration,
            activeMode: ev.layoutMode,
          });
        } else if (ev.action === "set_frame_mode" && ev.frameMode) {
          applyDraftCalibrationFromEvent({
            ...useLayoutStore.getState().draftCalibration,
            frameHighlightMode: ev.frameMode,
          });
        } else if (ev.action === "set_backdrop" && ev.backdrop !== undefined) {
          setPreviewBackdrop(ev.backdrop);
        } else if (ev.action === "trigger_bomb") {
          setActiveScene("match");
          useMatchStore.getState().triggerBombAlert();
        } else if (ev.action === "apply_preset" && ev.preset) {
          // Phase A2：共享场景预设——按同一份快照走真实 adapt 链路渲染 mock 态。
          setActiveScene("match");
          const snapshot = buildScenarioSnapshot(ev.preset);
          if (snapshot) {
            useMatchStore.getState().setDataMode("mock");
            useMatchStore.getState().applyMockSnapshot(snapshot);
          }
        } else if (ev.action === "set_data_mode" && ev.dataMode) {
          useMatchStore.getState().setDataMode(ev.dataMode);
        } else if (ev.action === "simulate_draw") {
          setActiveScene("match");
          useMatchStore.getState().simulateDraw();
        } else if (ev.action === "reset_mock") {
          useMatchStore.getState().resetMockMatch();
          useDraftStore.getState().resetMockDraft();
          const artLang = useSettingsStore.getState().preferredArtLang;
          void useMatchStore.getState().hydrateMockCards(artLang);
          void useDraftStore.getState().hydrateMockCards(artLang);
        }
      }),
    ];

    const handleDomMove = (e: MouseEvent) => {
      hitTestHoverAtPoint(e.clientX, e.clientY);
    };
    const handleKeyDown = (e: KeyboardEvent) => {
      if (!isTauriRuntime() && e.altKey && (e.key === "l" || e.key === "L")) {
        e.preventDefault();
        setEditMode(!useLayoutStore.getState().isEditMode, false);
      }
    };

    // 启动竞态兜底：Rust 首帧广播可能早于本 WebView 注册监听，主动补拉一次。
    void useMatchStore.getState().loadDeckView();
    void getLiveMatchSnapshot()
      .then((snapshot) => {
        const store = useMatchStore.getState();
        store.applyMatchUpdate(snapshot);
        store.ensureCards(collectSnapshotArenaIds(snapshot));
        if (
          snapshot.inMatch &&
          snapshot.matchId &&
          snapshot.matchId !== autoShowMatchRef.current
        ) {
          autoShowMatchRef.current = snapshot.matchId;
          if (useSettingsStore.getState().autoShowOnMatch) {
            void requestOverlayMatchAutoshow(snapshot.matchId).catch(
              () => undefined
            );
          }
        }
      })
      .catch(() => undefined);

    window.addEventListener("resize", syncLocalViewport);
    window.addEventListener("mousemove", handleDomMove);
    window.addEventListener("keydown", handleKeyDown);

    return () => {
      window.removeEventListener("resize", syncLocalViewport);
      window.removeEventListener("mousemove", handleDomMove);
      window.removeEventListener("keydown", handleKeyDown);
      for (const p of unlistenPromises) {
        void p.then((unlisten) => unlisten());
      }
    };
  }, [
    applyDraftCalibrationFromEvent,
    applyOverlayLayoutFromEvent,
    applyPreferencesFromEvent,
    setActiveScene,
    setEditMode,
    setGameRect,
    setPreviewBackdrop,
  ]);

  const showMatchPanels =
    replayFrame !== null ||
    dataMode === "mock" ||
    (liveSnapshot?.inMatch === true && liveSnapshot.playerDeck.length > 0);

  return (
    <div
      style={appearanceStyle}
      className={`relative h-screen w-screen overflow-hidden ${
        previewBackdrop && !isTauriRuntime()
          ? "bg-[radial-gradient(circle_at_50%_40%,#1f2636_0%,#0b0e14_75%)]"
          : "bg-transparent"
      }`}
    >
      {/* Offline QA simulated game table grid backdrop */}
      {previewBackdrop && !isTauriRuntime() && (
        <div
          aria-hidden="true"
          className="pointer-events-none absolute inset-0 opacity-25"
          style={{
            backgroundImage:
              "linear-gradient(to right, rgba(255,255,255,0.06) 1px, transparent 1px), linear-gradient(to bottom, rgba(255,255,255,0.06) 1px, transparent 1px)",
            backgroundSize: "48px 48px",
          }}
        />
      )}

      {/* Alt+L Edit Mode perimeter frame + bottom pill */}
      {isEditMode && (
        <>
          <div
            aria-hidden="true"
            className="pointer-events-none fixed inset-1 z-40 rounded-xl border-2 border-dashed border-edit-mode"
          />
          {/* Batch 1：去掉全屏网格，改为轻暗幕 + 16:9 安全区虚线框，避免"不明显示"。 */}
          <div
            aria-hidden="true"
            className="pointer-events-none fixed inset-0 z-0 bg-black/15"
          />
          {calibration && (
            <div
              aria-hidden="true"
              className="pointer-events-none fixed z-0 rounded-sm border border-dashed border-edit-mode/50"
              style={{
                left:
                  calibration.safeViewport.x - calibration.logical.x,
                top:
                  calibration.safeViewport.y - calibration.logical.y,
                width: calibration.safeViewport.width,
                height: calibration.safeViewport.height,
              }}
            />
          )}
          <div className="pointer-events-none fixed bottom-3 left-1/2 z-40 -translate-x-1/2 rounded-full frosted-panel border border-edit-mode/60 px-3 py-1 text-[11px] font-medium text-accent-trick shadow-lg tabular-nums">
            {t("overlay.editMode")} ·{" "}
            {calibration
              ? t("overlay.editHud", {
                  pw: Math.round(calibration.physical.width),
                  ph: Math.round(calibration.physical.height),
                  dpr: Math.round(calibration.dpr * 100),
                  lw: Math.round(calibration.logical.width),
                  lh: Math.round(calibration.logical.height),
                })
              : `${Math.round(gameRect.width)}×${Math.round(gameRect.height)} @ ${Math.round(gameRect.scaleFactor * 100)}%`}
            {calibration && !calibration.mtgaDetected
              ? ` · ${t("overlay.calibrationNoMtga")}`
              : ""}
          </div>
          {(DEBUG_HOTZONES_ENABLED && DEV_BUILD) && (
            <HotzoneDebugLayer />
          )}
        </>
      )}

      {/* Scene A: Match Deck & Limited Assist Overlay */}
      {activeScene === "match" &&
        (showMatchPanels ? (
          <>
            <BombAlertToast />
            <OpponentPanel />
            <PlayerDeckPanel />
            <ReplayStatusCapsule />
          </>
        ) : (
          <>
            {/* Issue #65：大厅/进房同步期极简状态胶囊（锁定态纯穿透零热区）。 */}
            <WaitingStatusCapsule />
            {isEditMode && liveSnapshot?.inMatch !== true && (
              <>
                {/* D-Q4④：编辑态且无对局时给出主面板占位骨架，方便提前拖位置 */}
                <EditPlaceholderPanel
                  panelKey="playerDeck"
                  title="overlay.playerDeckTitle"
                  widthPx={270}
                  heightPx={360}
                />
                <EditPlaceholderPanel
                  panelKey="opponent"
                  title="overlay.opponentTitle"
                  widthPx={270}
                  heightPx={260}
                />
              </>
            )}
          </>
        ))}

      {/* Scene B: Draft AI Recommendation Overlays + Brief */}
      {activeScene === "draft" && (
        <>
          <DraftCardOverlays />
          <DraftBriefPanel />
        </>
      )}

      {/* z-50 Topmost Smart Hover Preview */}
      <CardHoverPreview />
    </div>
  );
}
