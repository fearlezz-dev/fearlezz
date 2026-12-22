// How a picture is drawn large on the work page.

/** The narrowest a large picture is drawn, as width over height: a phone's screen, or for a wider
 * one a little wider than a square. A longer page shows its changed part at that shape. */
const narrowest = (width: number) => (width > 600 ? 1.2 : 0.46);

/** How a picture of `size` is drawn large: its room kept before it loads, never above its own
 * size, and one far taller than the window cut to where it first changed. */
export function largeStyle(size: [number, number] | undefined, box: [number, number, number, number] | undefined): Record<string, string> | undefined {
  if (!size?.[0] || !size[1]) return undefined;
  const [w, h] = size;
  const ratio = Math.max(w / h, narrowest(w));
  const seen = w / ratio;
  const middle = box ? (box[1] + box[3]) / 2 : 0;
  const top = h > seen ? Math.min(1, Math.max(0, (middle - seen / 2) / (h - seen))) : 0;
  return { width: `min(100%, ${w}px, ${(36 * ratio).toFixed(2)}vh)`, "aspect-ratio": ratio.toFixed(4), "object-position": `50% ${(top * 100).toFixed(1)}%` };
}
