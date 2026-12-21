// The window's full screen state, and the lyrics taking over the app window.
import { backend, report } from '../app.svelte';

const CANVAS_KEY = 'anacrusis.canvas';
const wantsCanvas = () => {
  try {
    return localStorage.getItem(CANVAS_KEY) !== 'off';
  } catch {
    return true;
  }
};

export const screen = $state({ full: false, immersive: false, canvas: wantsCanvas() });

/** The window went in or out of full screen: macOS leaves the page without keyboard focus. */
let lastFull = false;

/**
 * macOS animates a full screen change for most of a second and drops the page's
 * keyboard focus when it ends, so ask for it back a few times along the way.
 */
function refocus(): void {
  for (const wait of [150, 500, 1100]) setTimeout(() => void backend.focusWindow().catch(() => undefined), wait);
}

function setFull(full: boolean): void {
  screen.full = full;
  backend
    .setFullscreen(full)
    .then(refocus)
    .catch((error: unknown) => {
      screen.full = !full;
      report(error);
    });
}

export const toggleFullscreen = (): void => setFull(!screen.full);

// Lyrics fill the app window only; the window's own full screen is a separate switch.
export function enterImmersive(): void {
  screen.immersive = true;
}

export function exitImmersive(): void {
  screen.immersive = false;
}

/** The window changed size: macOS may have moved it in or out of full screen. */
export async function syncFullscreen(): Promise<void> {
  const full = await backend.isFullscreen().catch(() => screen.full);
  screen.full = full;
  if (full === lastFull) return;
  lastFull = full;
  // The transition takes keyboard focus with it, whoever started it.
  refocus();
}

export function toggleCanvas(): void {
  screen.canvas = !screen.canvas;
  try {
    localStorage.setItem(CANVAS_KEY, screen.canvas ? 'on' : 'off');
  } catch {
    // Private mode: the choice lasts until the window closes.
  }
}
