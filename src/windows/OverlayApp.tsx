import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { CardHoverPreview } from "@/components/card/CardHoverPreview";
import { BombAlertToast } from "@/components/overlay/BombAlertToast";
import { DraftBriefPanel } from "@/components/overlay/DraftBriefPanel";
import { DraftCardOverlays } from "@/components/overlay/DraftCardOverlays";
import { EditPlaceholderPanel } from "@/components/overlay/EditPlaceholderPanel";
import { LimitedTricksWidget } from "@/components/overlay/LimitedTricksWidget";
import { ManaCapsule } from "@/components/overlay/ManaCapsule";
import { OpponentPanel } from "@/components/overlay/OpponentPanel";
import { PlayerDeckPanel } from "@/components/overlay/PlayerDeckPanel";
import { WaitingStatusBar } from "@/components/overlay/WaitingStatusBar";
import {
  getLiveMatchSnapshot,
  isTauriRuntime,
  onAppPreferencesChanged,
  onCalibrationState,
  onCardsImagesHydrated,
  onCursorPos,
  onDraftCalibrationSaved,
  onEditModeChanged,
  onGameRect,
  onLayoutSaved,
  onMatchUpdate,
  onMockControl,
  onVisibilityChanged,
} from "@/lib/tauri";
import { useDraftStore } from "@/stores/draftStore";
import { hitTestHoverAtPoint, useHoverStore } from "@/stores/hoverStore";
import {
  computeSafe16By9Viewport,
  useLayoutStore,
} from "@/stores/layoutStore";
import { useMatchStore } from "@/stores/matchStore";
import { useSettingsStore } from "@/stores/settingsStore";
import type { CalibrationState } from "@/types/tracker";

export function OverlayApp() {
  const { t } = useTranslation();
  const isEditMode = useLayoutStore((s) => s.isEditMode);
  const [calibration, setCalibration] = useState<CalibrationState | null>(null);
  const formatCategory = useMatchStore((s) => s.matchState.formatCategory);
  const openManaCapsule = useSettingsStore((s) => s.openManaCapsule);
  const activeScene = useLayoutStore((s) => s.activeScene);
  const previewBackdrop = useLayoutStore((s) => s.previewBackdrop);
  const gameRect = useLayoutStore((s) => s.gameRect);
  const setEditMode = useLayoutStore((s) => s.setEditMode);
  const setActiveScene = useLayoutStore((s) => s.setActiveScene);
  const setPreviewBackdrop = useLayoutStore((s) => s.setPreviewBackdrop);
  const setGameRect = useLayoutStore((s) => s.setGameRect);
  const setCursorPos = useLayoutStore((s) => s.setCursorPos);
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
  const dataMode = useMatchStore((s) => s.dataMode);
  const liveSnapshot = useMatchStore((s) => s.liveSnapshot);
  const hydratedArtLangRef = useRef<"zh" | "en" | null>(null);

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
    void useDraftStore.getState().hydrateMockCards(preferredArtLang);
    if (hydratedArtLangRef.current === null) {
      hydratedArtLangRef.current = preferredArtLang;
      void useMatchStore.getState().hydrateMockCards(preferredArtLang);
      return;
    }
    if (hydratedArtLangRef.current === preferredArtLang) {
      return;
    }
    // 卡牌语言切换：对当前对局已见 id 只重取一次（不涉及 locale）。
    hydratedArtLangRef.current = preferredArtLang;
    void useMatchStore.getState().refreshCardsForLang(preferredArtLang);
  }, [prefsHydrated, preferredArtLang]);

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
        setCursorPos(ev);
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
        store.ensureCards([
          ...snapshot.playerDeck.map((count) => count.arenaId),
          ...snapshot.opponentPlayed.map((count) => count.arenaId),
          ...snapshot.opponentRevealedHandGrpIds,
          ...snapshot.opponentOpenManaLandGrpIds,
        ]);
      }),
      onCardsImagesHydrated((items) => {
        useMatchStore.getState().hydrateCards(items);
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
        store.ensureCards([
          ...snapshot.playerDeck.map((count) => count.arenaId),
          ...snapshot.opponentPlayed.map((count) => count.arenaId),
          ...snapshot.opponentRevealedHandGrpIds,
          ...snapshot.opponentOpenManaLandGrpIds,
        ]);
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
    setCursorPos,
    setEditMode,
    setGameRect,
    setPreviewBackdrop,
  ]);

  const isWaitingForMatch =
    dataMode === "live" && (liveSnapshot === null || liveSnapshot.inMatch === false);

  return (
    <div
      className={`relative h-screen w-screen overflow-hidden ${
        previewBackdrop
          ? "bg-[radial-gradient(circle_at_50%_40%,#1f2636_0%,#0b0e14_75%)]"
          : "bg-transparent"
      }`}
    >
      {/* Offline QA simulated game table grid backdrop */}
      {previewBackdrop && (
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
          {calibration && !calibration.mtgaDetected && (
            <div
              aria-hidden="true"
              className="pointer-events-none fixed inset-0 z-0 opacity-[0.16]"
              style={{
                backgroundImage:
                  "linear-gradient(to right, rgba(255,255,255,0.35) 1px, transparent 1px), linear-gradient(to bottom, rgba(255,255,255,0.35) 1px, transparent 1px)",
                backgroundSize: "24px 24px",
              }}
            />
          )}
          <div className="pointer-events-none fixed bottom-3 left-1/2 z-40 -translate-x-1/2 rounded-full frosted-panel border border-edit-mode/60 px-3 py-1 text-[11px] font-medium text-accent-trick shadow-lg tabular-nums">
            {t("overlay.editMode")} ·{" "}
            {calibration
              ? t("overlay.calibrationTarget", {
                  w: Math.round(calibration.targetRect.width),
                  h: Math.round(calibration.targetRect.height),
                  dpr: Math.round(calibration.dpr * 100),
                })
              : `${Math.round(gameRect.width)}×${Math.round(gameRect.height)} @ ${Math.round(gameRect.scaleFactor * 100)}%`}
            {calibration && !calibration.mtgaDetected
              ? ` · ${t("overlay.calibrationNoMtga")}`
              : ""}
          </div>
        </>
      )}

      {/* Scene A: Match Deck & Limited Assist Overlay */}
      {activeScene === "match" &&
        (isWaitingForMatch ? (
          <>
            {/* Live 模式且无对局：可拖迷你状态条（D7/Q6） */}
            <WaitingStatusBar />
            {/* D-Q4④：编辑态且无对局时给出主面板占位骨架，方便提前拖位置 */}
            {isEditMode && (
              <>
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
        ) : (
          <>
            <BombAlertToast />
            <OpponentPanel />
            <PlayerDeckPanel />
            {formatCategory === "limited" ? (
              <LimitedTricksWidget />
            ) : openManaCapsule ? (
              <ManaCapsule />
            ) : null}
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
