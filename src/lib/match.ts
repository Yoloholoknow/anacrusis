import type { Track } from './backend/types';
import { names } from './format';

/** Positions of the tracks matching the filter, or null when there is none. */
export function matching(tracks: (Track | undefined)[], filter: string): number[] | null {
  const q = filter.trim().toLocaleLowerCase();
  if (!q) return null;
  const found: number[] = [];
  tracks.forEach((t, i) => {
    if (t && `${t.title}\n${names(t.artists)}\n${t.album.name}`.toLocaleLowerCase().includes(q)) found.push(i);
  });
  return found;
}
