// Loading helpers for views: cached so back/forward is instant, and a late
// answer never overwrites a newer one.
import { untrack } from 'svelte';
import { report } from './app.svelte';
import type { BackendError, Page } from './backend/types';

const cache = new Map<string, unknown>();
export const clearCache = (): void => cache.clear();
/** For view state that should survive Back; forgotten with the rest on sign-out. */
export const keep = (key: string, value: unknown): void => void cache.set(key, value);
export const kept = <T>(key: string): T | undefined => cache.get(key) as T | undefined;

export function resource<T>(key: () => string, fetch: () => Promise<T>, version: () => unknown = () => 0) {
  let data = $state.raw<T | undefined>(untrack(() => cache.get(key()) as T | undefined));
  let error = $state.raw<BackendError | null>(null);
  let attempt = $state(0);
  let request = 0;

  $effect(() => {
    const k = key();
    version();
    void attempt;
    const id = ++request;
    untrack(() => {
      data = cache.get(k) as T | undefined;
      error = null;
      fetch().then(
        (value) => {
          if (id !== request) return;
          cache.set(k, value);
          data = value;
        },
        (e: BackendError) => {
          if (id !== request) return;
          if (data === undefined) error = e;
          else report(e);
        },
      );
    });
    // A view that is gone has no use for the answer, or the failure.
    return () => void request++;
  });

  return {
    get data() { return data; },
    get error() { return error; },
    retry: () => void attempt++,
  };
}

const PAGE = 100;
interface Saved<T> { items: (T | undefined)[]; total: number }

/** A long list fetched a page at a time, around whatever is on screen. */
export function paged<T>(key: string, fetch: (offset: number, limit: number) => Promise<Page<T>>) {
  const saved = cache.get(key) as Saved<T> | undefined;
  let items = $state.raw<(T | undefined)[]>(saved?.items ?? []);
  let total = $state<number | null>(saved?.total ?? null);
  let error = $state.raw<BackendError | null>(null);
  let fresh: boolean[] = [];
  let want: [number, number] = [0, PAGE];
  let busy = false;
  let generation = 0;
  let gone = false;

  // Leaving the view stops the paging.
  $effect(() => () => {
    gone = true;
    generation++;
  });

  async function pump(): Promise<void> {
    if (gone || busy || untrack(() => error)) return;
    busy = true;
    const mine = generation;
    try {
      let asked = false;
      while (mine === generation) {
        const known = untrack(() => total);
        const end = known === null ? 1 : Math.min(want[1], known);
        let i = known === null ? 0 : want[0];
        while (i < end && fresh[i]) i++;
        // Ask at least once, so an emptied list is noticed.
        if (i >= end) {
          if (asked || fresh.some(Boolean)) break;
          i = 0;
        }
        const page = await fetch(i, PAGE);
        asked = true;
        if (mine !== generation) break;
        const next = untrack(() => items).slice(0, page.total);
        next.length = page.items.length ? page.total : Math.min(i, page.total);
        page.items.forEach((item, k) => {
          next[i + k] = item;
          fresh[i + k] = true;
        });
        items = next;
        total = next.length;
        cache.set(key, { items: next, total: next.length });
        if (!page.items.length) break;
      }
    } catch (e) {
      if (mine === generation) {
        if (untrack(() => total) === null) error = e as BackendError;
        else report(e);
      }
    } finally {
      busy = false;
      if (mine !== generation) void pump();
    }
  }

  return {
    get items() { return items; },
    get total() { return total; },
    get error() { return error; },
    ensure(from: number, to: number) {
      want = [Math.max(0, from), Math.max(PAGE, to)];
      void pump();
    },
    /** Reloads what is wanted, keeping the old rows until then. */
    refresh() {
      generation++;
      fresh = [];
      // Rows nobody is looking at would be stale, and shifted, so drop them.
      items = items.map((item, i) => (i >= want[0] && i < want[1] ? item : undefined));
      error = null;
      void pump();
    },
  };
}
