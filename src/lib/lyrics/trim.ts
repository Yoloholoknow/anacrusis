// Some Canvas clips have a flat border baked into the picture. Phones crop it
// off the sides; a wide window shows it, so it is found and zoomed past.

/** A wider flat margin than this is part of the picture, not a frame around it. */
const MAX_INSET = 0.08;
/** How far a pixel may stray from the border's colour (compression noise). */
const TOLERANCE = 12;

/**
 * The share of each edge to cut from an RGBA frame, 0 if it has no border.
 * A border is a thin flat strip of one colour on two opposite edges.
 */
export function borderInset(data: ArrayLike<number>, width: number, height: number): number {
  const pixel = (x: number, y: number) => (y * width + x) * 4;

  /** Colour and thickness of the flat strip along one edge. */
  const edge = (length: number, depth: number, at: (along: number, inward: number) => number) => {
    const first = at(0, 0);
    const colour = [data[first], data[first + 1], data[first + 2]];
    const flat = (inward: number) => {
      for (let along = 0; along < length; along++) {
        const p = at(along, inward);
        if (colour.some((c, i) => Math.abs(data[p + i] - c) > TOLERANCE)) return false;
      }
      return true;
    };
    const limit = Math.floor(depth * MAX_INSET);
    let thick = 0;
    while (thick <= limit && flat(thick)) thick++;
    return { colour, share: thick > 0 && thick <= limit ? (thick + 1) / depth : 0 };
  };

  const pair = (a: ReturnType<typeof edge>, b: ReturnType<typeof edge>) =>
    a.share && b.share && a.colour.every((c, i) => Math.abs(c - b.colour[i]) <= TOLERANCE) ? Math.max(a.share, b.share) : 0;

  const sides = pair(
    edge(height, width, (y, x) => pixel(x, y)),
    edge(height, width, (y, x) => pixel(width - 1 - x, y)),
  );
  const ends = pair(
    edge(width, height, (x, y) => pixel(x, y)),
    edge(width, height, (x, y) => pixel(x, height - 1 - y)),
  );
  return Math.min(Math.max(sides, ends), MAX_INSET);
}
