type Anchor = Pick<DOMRect, "left" | "right" | "top" | "bottom">;

/** All coordinates are CSS pixels in the Dashboard viewport, including at high DPI. */
export function previewBox(rect: Anchor, width: number, height: number, double: boolean) {
  const gap = 8;
  const faces = double ? 2 : 1;
  const freeRight = width - rect.right;
  const freeLeft = rect.left;
  const available = Math.max(freeRight, freeLeft) - gap * 2;
  const ideal = double ? 224 : 256;
  const space = available >= 150 * faces ? available : width - gap * 2;
  const face = Math.floor(Math.max(1, Math.min(ideal, (space - gap * (faces - 1)) / faces,
    (height - gap * 2) * 5 / 7)));
  const w = face * faces + gap * (faces - 1);
  const h = Math.ceil(face * 7 / 5);
  const left = freeRight >= w + gap * 2 || freeRight >= freeLeft
    ? rect.right + gap : rect.left - gap - w;
  const top = available >= w ? rect.top : height - rect.bottom >= h + 2 * gap
    ? rect.bottom + gap : rect.top - gap - h;
  return {
    left: Math.max(gap, Math.min(width - gap - w, left)),
    top: Math.max(gap, Math.min(height - gap - h, top)),
    width: w, height: h,
  };
}
