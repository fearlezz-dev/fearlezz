// Pictures the tests make up, and what a screenshot shows of them.
import { crc32, deflateSync } from "node:zlib";
import type { Page } from "@playwright/test";

export type Colour = readonly [number, number, number];
export type Box = { x: number; y: number; width: number; height: number };

/** A PNG of `width` by `height` pixels, each in the colour `at` gives it. */
export function png(width: number, height: number, at: (x: number, y: number) => Colour): Buffer {
  const chunk = (type: string, data: Buffer) => {
    const body = Buffer.concat([Buffer.from(type, "latin1"), data]);
    const [size, sum] = [Buffer.alloc(4), Buffer.alloc(4)];
    size.writeUInt32BE(data.length);
    sum.writeUInt32BE(crc32(body));
    return Buffer.concat([size, body, sum]);
  };
  const head = Buffer.alloc(13);
  head.writeUInt32BE(width, 0);
  head.writeUInt32BE(height, 4);
  head.set([8, 2], 8); // Eight bits a channel, RGB.
  const rows = Buffer.alloc(height * (1 + width * 3)); // Each row begins with its filter: none.
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) rows.set(at(x, y), y * (1 + width * 3) + 1 + x * 3);
  }
  const signature = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
  return Buffer.concat([signature, chunk("IHDR", head), chunk("IDAT", deflateSync(rows)), chunk("IEND", Buffer.alloc(0))]);
}

/** The pixels of `box`, in pixels of the PNG `image`, row by row. The browser of `page` decodes it. */
export async function pixels(page: Page, image: Buffer, box: Box): Promise<Colour[][]> {
  const flat = await page.evaluate(
    async ([data, { x, y, width, height }]) => {
      const bytes = Uint8Array.from(atob(data), (c) => c.charCodeAt(0));
      const decoded = await createImageBitmap(new Blob([bytes], { type: "image/png" }));
      const pen = new OffscreenCanvas(width, height).getContext("2d")!;
      pen.drawImage(decoded, -x, -y);
      return Array.from(pen.getImageData(0, 0, width, height).data);
    },
    [image.toString("base64"), box] as const,
  );
  return Array.from({ length: box.height }, (_, y) =>
    Array.from({ length: box.width }, (_, x): Colour => {
      const i = (y * box.width + x) * 4;
      return [flat[i]!, flat[i + 1]!, flat[i + 2]!];
    }),
  );
}

/** How far two colours are apart in lightness, as WCAG counts it: 3 is enough for a line. */
export function contrast(a: Colour, b: Colour): number {
  const light = (colour: Colour) => {
    const [r, g, b] = colour.map((v) => (v / 255 <= 0.04045 ? v / 255 / 12.92 : ((v / 255 + 0.055) / 1.055) ** 2.4)) as [number, number, number];
    return 0.2126 * r + 0.7152 * g + 0.0722 * b;
  };
  const [one, two] = [light(a), light(b)];
  return (Math.max(one, two) + 0.05) / (Math.min(one, two) + 0.05);
}

/**
 * How much of the line around `mark` a person can tell from the flat colour `ground` it lies on:
 * the share of its least visible side. `mark` is in units of `scale` pixels of the PNG `image`.
 */
export async function visible(page: Page, image: Buffer, mark: Box, scale: number, ground: Colour): Promise<number> {
  const near = 5; // How far from the edge of the mark its line may lie.
  const middle = (from: number, size: number) => [from + size * 0.2, size * 0.6] as const; // Without the corners, where sides cross.
  const [x, width] = middle(mark.x, mark.width);
  const [y, height] = middle(mark.y, mark.height);
  const sides: Box[] = [
    { x, width, y: mark.y - near, height: 2 * near },
    { x, width, y: mark.y + mark.height - near, height: 2 * near },
    { y, height, x: mark.x - near, width: 2 * near },
    { y, height, x: mark.x + mark.width - near, width: 2 * near },
  ];
  const shares: number[] = [];
  for (const [i, side] of sides.entries()) {
    const at = (v: number) => Math.round(v * scale);
    const rows = await pixels(page, image, { x: at(side.x), y: at(side.y), width: at(side.width), height: at(side.height) });
    // Each line across the side should meet the mark somewhere.
    const across = i < 2 ? rows[0]!.map((_, n) => rows.map((row) => row[n]!)) : rows;
    shares.push(across.filter((line) => line.some((colour) => contrast(colour, ground) >= 3)).length / across.length);
  }
  return Math.min(...shares);
}
