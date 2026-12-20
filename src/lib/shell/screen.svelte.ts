// The window's full screen state, and the lyrics taking over all of it.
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

/** The lyrics put the window into full screen, so leaving them takes it out. */
let entered = false;
/** The window has reported full screen since the lyrics took over. */
let seen = false;

function setFull(full: boolean): void {
  screen.full = full;
  backend.setFullscreen(full).catch((error: unknown) => {
    screen.full = !full;
    report(error);
  });
}

export const toggleFullscreen = (): void => setFull(!screen.full);

export function enterImmersive(): void {
  if (screen.immersive) return;
  screen.immersive = true;
  entered = !screen.full;
  seen = screen.full;
  if (entered) setFull(true);
}

export function exitImmersive(): void {
  if (!screen.immersive) return;
  screen.immersive = false;
  if (entered) setFull(false);
  entered = false;
}

/** The window changed size: macOS may have taken it out of full screen. */
export async function syncFullscreen(): Promise<void> {
  const full = await backend.isFullscreen().catch(() => screen.full);
  screen.full = full;
  if (!screen.immersive) return;
  // While the window is still animating in, it does not report full yet.
  if (full) seen = true;
  else if (seen) {
    screen.immersive = false;
    entered = false;
  }
}

export function toggleCanvas(): void {
  screen.canvas = !screen.canvas;
  try {
    localStorage.setItem(CANVAS_KEY, screen.canvas ? 'on' : 'off');
  } catch {
    // Private mode: the choice lasts until the window closes.
  }
}
