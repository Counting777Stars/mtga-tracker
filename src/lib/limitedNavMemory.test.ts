import { describe, expect, it } from "vitest";
import {
  DEFAULT_LIMITED_STATE,
  parseRememberedLimitedState,
} from "./limitedNavMemory";

describe("parseRememberedLimitedState", () => {
  it("defaults to AI draft picks live view when empty or invalid", () => {
    expect(parseRememberedLimitedState(null)).toEqual(DEFAULT_LIMITED_STATE);
    expect(parseRememberedLimitedState("not-json")).toEqual(DEFAULT_LIMITED_STATE);
    expect(parseRememberedLimitedState('{"view":"other"}')).toEqual({
      view: "picks",
      history: false,
    });
  });

  it("restores previously recorded sub-view and history mode", () => {
    expect(
      parseRememberedLimitedState('{"view":"picks","history":true}'),
    ).toEqual({ view: "picks", history: true });
    expect(
      parseRememberedLimitedState('{"view":"build","history":false}'),
    ).toEqual({ view: "build", history: false });
  });
});
