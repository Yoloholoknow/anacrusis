// The side panel: whether it is open (remembered) and which list it shows.
const KEY = 'anacrusis.panel';
const read = () => {
  try {
    return localStorage.getItem(KEY) !== 'closed';
  } catch {
    return true;
  }
};

export const panel = $state({ open: read(), tab: 'now' as 'now' | 'queue' });

/** How the panel was before the queue borrowed it. */
let openBefore = true;

export const showingQueue = (): boolean => panel.open && panel.tab === 'queue';

export function openQueue(): void {
  if (showingQueue()) return;
  openBefore = panel.open;
  panel.open = true;
  panel.tab = 'queue';
}

export function closeQueue(): void {
  panel.tab = 'now';
  panel.open = openBefore;
}

export const toggleQueue = (): void => (showingQueue() ? closeQueue() : openQueue());

export function togglePanel(): void {
  if (showingQueue()) {
    panel.tab = 'now';
    panel.open = true;
  } else panel.open = !panel.open;
  try {
    localStorage.setItem(KEY, panel.open ? 'open' : 'closed');
  } catch {
    // Private mode: the choice lasts until the window closes.
  }
}
