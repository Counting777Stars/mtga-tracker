export function limitedDeckWorkbenchSourceKey(engineSource?: string | null): string {
  if (!engineSource) return "work.waiting";
  switch (engineSource) {
    case "ai_deckbuilder":
      return "work.model";
    case "cloud_synergy_deck":
      return "work.synergy";
    case "local":
      return "work.local";
    default:
      return "playerHub.unknown";
  }
}

export function limitedDeckOverlaySourceKey(engineSource?: string | null): string {
  switch (engineSource) {
    case "ai_deckbuilder":
      return "overlay.limitedDeckSourceAi";
    case "cloud_synergy_deck":
      return "overlay.limitedDeckSourceSynergy";
    default:
      return "overlay.limitedDeckSourceLocal";
  }
}
