import { describe, expect, it } from "vitest";
import { previewBox } from "./dashboardPreview";

describe("dashboard card preview", () => {
  it("flips before the right edge and clears the anchor", () => {
    const left = previewBox({ left: 12, right: 300, top: 10, bottom: 35 }, 960, 640, false);
    expect(left.left).toBeGreaterThan(300);
    const right = previewBox({ left: 600, right: 950, top: 600, bottom: 630 }, 960, 640, true);
    expect(right.left + right.width).toBeLessThan(600);
    expect(right.top + right.height).toBeLessThan(640);
  });

  it("places the preview below a full width row if possible", () => {
    expect(previewBox({ left: 10, right: 950, top: 72, bottom: 100 }, 960, 640, true).top)
      .toBeGreaterThan(100);
  });

  it.each([1, 1.25, 1.5, 2])("fits both faces under %sx scaling", scale => {
    const width = 960 / scale, height = 640 / scale;
    for (const double of [false, true]) {
      for (const x of [0, width / 2, width - 100]) {
        const box = previewBox({ left: x, right: x + 100, top: height - 28, bottom: height }, width, height, double);
        expect(box.left).toBeGreaterThanOrEqual(8);
        expect(box.top).toBeGreaterThanOrEqual(8);
        expect(box.left + box.width).toBeLessThanOrEqual(width - 8);
        expect(box.top + box.height).toBeLessThanOrEqual(height - 8);
        expect(box.height).toBeGreaterThan(100);
      }
    }
  });
});
