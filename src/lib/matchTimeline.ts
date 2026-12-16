export type Play = {
  turn: number;
  mine: boolean;
  activeMine: boolean;
  arenaId: number;
  kind:
    | "cast"
    | "land"
    | "enter"
    | "leave"
    | "move"
    | "token"
    | "transform"
    | "countered"
    | "life";
  token: boolean;
  destination: string | null;
  lifeDelta?: number | null;
  lifeTotal?: number | null;
  myLife?: number | null;
  oppLife?: number | null;
};

export interface TurnLifeSummary {
  myStart: number | null;
  myEnd: number | null;
  oppStart: number | null;
  oppEnd: number | null;
}

export function summarizeTurnLife(plays: readonly Play[]): TurnLifeSummary {
  let myEnd: number | null = null;
  let oppEnd: number | null = null;
  let myDeltaSum = 0;
  let oppDeltaSum = 0;

  for (const play of plays) {
    if (typeof play.myLife === "number") {
      myEnd = play.myLife;
    }
    if (typeof play.oppLife === "number") {
      oppEnd = play.oppLife;
    }
    if (play.kind === "life" && typeof play.lifeDelta === "number") {
      if (play.mine) {
        myDeltaSum += play.lifeDelta;
      } else {
        oppDeltaSum += play.lifeDelta;
      }
    }
  }

  return {
    myStart: myEnd != null ? myEnd - myDeltaSum : null,
    myEnd,
    oppStart: oppEnd != null ? oppEnd - oppDeltaSum : null,
    oppEnd,
  };
}

export function formatLifeDelta(delta: number): string {
  return delta > 0 ? `+${delta}` : String(delta);
}

export function formatTurnLifeRange(
  start: number | null,
  end: number | null
): string | null {
  if (end == null) {
    return null;
  }
  if (start != null && start !== end) {
    return `${start} → ${end}`;
  }
  return String(end);
}
