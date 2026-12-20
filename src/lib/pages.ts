import type { Page } from './backend/types';

/** Every page of a list short enough to hold whole. */
export async function everything<T extends { uri: string }>(fetch: (offset: number, limit: number) => Promise<Page<T>>): Promise<T[]> {
  const all = new Map<string, T>();
  // Step by what was asked: a page can come back short of the rows it covers.
  for (let offset = 0; ; offset += 50) {
    const page = await fetch(offset, 50);
    for (const item of page.items) all.set(item.uri, item);
    if (offset + 50 >= page.total) return [...all.values()];
  }
}
