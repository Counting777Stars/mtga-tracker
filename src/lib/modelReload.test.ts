import { describe, expect, it } from "vitest";
import { clearExpiredReloadStatus, IDLE_RELOAD_STATUS, mergeReloadStatus } from "./modelReload";

describe("modelReload helpers", () => {
  it("accepts strictly newer revisions and drops stale/duplicate updates", () => {
    const busy = mergeReloadStatus(IDLE_RELOAD_STATUS, { revision: 1, phase: "busy" });
    expect(busy).toEqual({ revision: 1, phase: "busy" });

    const done = mergeReloadStatus(busy, { revision: 2, phase: "done" });
    expect(done).toEqual({ revision: 2, phase: "done" });

    // Duplicate revision from both event + invoke return is ignored idempotently.
    expect(mergeReloadStatus(done, { revision: 2, phase: "done" })).toBe(done);
    // Late older revision never overwrites newer state.
    expect(mergeReloadStatus(done, { revision: 1, phase: "busy" })).toBe(done);
  });

  it("clears expired status only when revision has not advanced", () => {
    const failed = { revision: 4, phase: "denied" as const };
    expect(clearExpiredReloadStatus(failed, 4)).toEqual({ revision: 4, phase: "idle" });
    expect(clearExpiredReloadStatus({ revision: 5, phase: "busy" }, 4)).toEqual({
      revision: 5,
      phase: "busy",
    });
  });
});
