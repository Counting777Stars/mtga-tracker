import { useEffect, useState } from "react";
import {
  getRegisteredHotzonesSnapshot,
  subscribeHotzoneResync,
} from "@/stores/hotzoneStore";
import { useLayoutStore } from "@/stores/layoutStore";

/**
 * 开发者热区透视层（Phase 3e D-R6.2）。
 *
 * 编辑态下按 hotzoneStore 实际同步给 Rust 的矩形绘制青色描边 + id，
 * 实机一眼验证"按钮有没有注册热区、折叠区展开后坐标有没有漂移"。
 */
export function HotzoneDebugLayer() {
  const isEditMode = useLayoutStore((s) => s.isEditMode);
  const [hotzones, setHotzones] = useState(() =>
    getRegisteredHotzonesSnapshot()
  );

  useEffect(() => {
    const refresh = () => setHotzones(getRegisteredHotzonesSnapshot());
    const unsubscribe = subscribeHotzoneResync(refresh);
    const timer = window.setInterval(refresh, 500);
    return () => {
      unsubscribe();
      window.clearInterval(timer);
    };
  }, []);

  if (!isEditMode) {
    return null;
  }

  return (
    <div className="pointer-events-none fixed inset-0 z-[60]">
      {hotzones.map((zone) => (
        <div
          key={zone.id}
          className="absolute rounded border border-cyan-400/80 bg-cyan-400/10"
          style={{
            left: zone.rect.x,
            top: zone.rect.y,
            width: zone.rect.width,
            height: zone.rect.height,
          }}
        >
          <span className="absolute -top-4 left-0 rounded bg-cyan-400/95 px-1 text-[9px] font-medium text-black">
            {zone.id}
          </span>
        </div>
      ))}
    </div>
  );
}
