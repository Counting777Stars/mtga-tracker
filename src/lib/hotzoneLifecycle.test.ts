import { describe, expect, it } from "vitest";
import {
  createHotzoneTracker,
  type HotzoneRectLike,
} from "./hotzoneLifecycle";

function fakeElement(rect: HotzoneRectLike) {
  return {
    getBoundingClientRect: () => rect,
  };
}

function collector() {
  const upserts: HotzoneRectLike[] = [];
  const removes: number[] = [];
  return {
    callbacks: {
      upsert: (rect: HotzoneRectLike) => upserts.push(rect),
      remove: () => removes.push(1),
    },
    upserts,
    removes,
  };
}

describe("createHotzoneTracker", () => {
  it("晚挂载：初始 null 不注册，attach 后才注册一次", () => {
    const sink = collector();
    const tracker = createHotzoneTracker(sink.callbacks);
    expect(tracker.isAttached()).toBe(false);

    tracker.attach(null);
    expect(sink.upserts).toHaveLength(0);
    expect(sink.removes).toHaveLength(1);

    tracker.attach(fakeElement({ left: 10, top: 20, width: 100, height: 24 }));
    expect(sink.upserts).toHaveLength(1);
    expect(sink.upserts[0]).toMatchObject({ left: 10, top: 20 });
  });

  it("兄弟折叠区展开后 resync 刷新 y 坐标（尺寸不变）", () => {
    const sink = collector();
    const tracker = createHotzoneTracker(sink.callbacks);
    const rect: HotzoneRectLike = { left: 10, top: 300, width: 100, height: 20 };
    tracker.attach(fakeElement(rect));

    // 模拟上方折叠区展开：下方热区被推下去，但自身宽高不变。
    rect.top = 460;
    tracker.resync();

    expect(sink.upserts).toHaveLength(2);
    expect(sink.upserts[1].top).toBe(460);
    expect(sink.removes).toHaveLength(0);
  });

  it("detach 注销并允许重新挂载（条件渲染来回切换）", () => {
    const sink = collector();
    const tracker = createHotzoneTracker(sink.callbacks);
    tracker.attach(fakeElement({ left: 0, top: 0, width: 10, height: 10 }));
    tracker.detach();
    expect(sink.removes).toHaveLength(1);

    tracker.attach(fakeElement({ left: 0, top: 0, width: 10, height: 10 }));
    expect(sink.upserts).toHaveLength(2);
  });
});
