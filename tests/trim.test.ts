import { describe, expect, it } from 'vitest';
import { borderInset } from '../src/lib/lyrics/trim';

const W = 90;
const H = 160;

/** A frame painted by `shade`, which gives each pixel a grey level. */
function frame(shade: (x: number, y: number) => number) {
  const data = new Uint8ClampedArray(W * H * 4);
  for (let y = 0; y < H; y++)
    for (let x = 0; x < W; x++) data.fill(shade(x, y), (y * W + x) * 4, (y * W + x) * 4 + 3);
  return data;
}
const picture = (x: number, y: number) => (x * 7 + y * 3) % 200;

describe('borderInset', () => {
  it('finds a thin frame and includes its soft inner edge', () => {
    const framed = frame((x, y) => (x < 3 || x >= W - 3 || y < 3 || y >= H - 3 ? 220 : picture(x, y)));
    expect(borderInset(framed, W, H)).toBeCloseTo(4 / W);
  });

  it('leaves an unframed picture alone', () => {
    expect(borderInset(frame(picture), W, H)).toBe(0);
  });

  it('takes a wide flat margin for background, not a border', () => {
    const dark = frame((x, y) => (x < 30 || x >= W - 30 ? 0 : picture(x, y)));
    expect(borderInset(dark, W, H)).toBe(0);
  });

  it('ignores a strip on one side only', () => {
    expect(borderInset(frame((x, y) => (x < 3 ? 220 : picture(x, y))), W, H)).toBe(0);
  });

  it('ignores a single flat colour', () => {
    expect(borderInset(frame(() => 0), W, H)).toBe(0);
  });
});
