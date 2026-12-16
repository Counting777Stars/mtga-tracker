import { useEffect, useState } from "react";
import {
  getLiveDraftSnapshot,
  onLiveDraftUpdate,
} from "@/lib/tauri";
import { useDraftStore } from "@/stores/draftStore";
import { useMatchStore } from "@/stores/matchStore";
import { useSettingsStore } from "@/stores/settingsStore";
import type { DraftLiveSnapshot } from "@/types/tracker";

/**
 * Phase 5A-2: bridge live draft updates into the overlay.
 *
 * Returns whether a live draft should own the overlay scene. It intentionally
 * does not mutate the user's mock `activeScene`; the overlay composes this flag
 * with the current data mode instead.
 */
export function useLiveDraftBridge(): boolean {
  const [liveDraftActive, setLiveDraftActive] = useState(false);
  const dataMode = useMatchStore((s) => s.dataMode);

  useEffect(() => {
    if (dataMode === "mock") {
      setLiveDraftActive(false);
      return;
    }
    let receivedUpdate = false;
    const applySnapshot = (snapshot: DraftLiveSnapshot) => {
      receivedUpdate = true;
      if (useMatchStore.getState().dataMode === "mock") {
        return;
      }
      if (snapshot.active) {
        setLiveDraftActive(true);
        void useDraftStore
          .getState()
          .applyLiveSnapshot(snapshot, useSettingsStore.getState().preferredArtLang);
      } else {
        setLiveDraftActive(false);
        useDraftStore.getState().clearLiveDraft();
      }
    };

    const unlisten = onLiveDraftUpdate(applySnapshot);

    void getLiveDraftSnapshot()
      .then((snapshot) => {
        if (snapshot) {
          applySnapshot(snapshot);
        } else if (!receivedUpdate && useMatchStore.getState().dataMode !== "mock") {
          setLiveDraftActive(false);
          useDraftStore.getState().clearLiveDraft();
        }
      })
      .catch(() => undefined);

    return () => {
      void unlisten.then((dispose) => dispose());
    };
  }, [dataMode]);

  return liveDraftActive;
}
