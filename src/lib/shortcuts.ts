// Window-wide keys. Only the ⌘ chords for search, lyrics and Settings fire while
// the user is typing. The single letters are the ones spot-tui used.
import { choosePlaylist, createPlaylist, deletePlaylist, muteTarget, nextRepeat, nextShuffle, pinPlaylist, renamePlaylist, saveAlbum, toggleLike } from './actions';
import { app, back, backend, forward, navigate, positionAt, report, toast } from './app.svelte';
import type { Snapshot } from './backend/types';
import { togglePanel, toggleQueue } from './shell/panel.svelte';
import { enterImmersive, exitImmersive, screen, toggleFullscreen } from './shell/screen.svelte';

const typing = (target: EventTarget | null) =>
  target instanceof HTMLElement && (target.isContentEditable || target.matches('input, textarea, select'));

/** Whether the focused thing wants the arrow keys for itself. A plain button does not. */
const usesArrows = (element: Element | null) =>
  element instanceof HTMLElement &&
  (element.isContentEditable ||
    element.matches('input, textarea, select, [role=slider], [role=listbox], [role=menu], [role=menuitem], [role=combobox], [role=tab], [role=radio], [role=option], [role=spinbutton]'));

// Whether focus last moved by mouse. (:focus-visible cannot tell: it turns on
// with the very keypress being handled.)
let pointed = false;
export const usedPointer = (): void => void (pointed = true);

export function toggleSearch(): void {
  navigate('search');
  app.searchFocus++;
}

export function toggleLyrics(): void {
  if (app.route.view === 'lyrics') back();
  else navigate('lyrics');
}

/** Escape: out of full screen lyrics first, then back. */
export const leave = (): void => (screen.immersive ? exitImmersive() : back());

export function togglePlay(): void {
  const playback = app.snapshot?.playback;
  if (playback?.track) (playback.position.playing ? backend.pause() : backend.resume()).catch(report);
}

// The level last asked for, until the engine has it: quick presses add up.
let wanted: number | null = null;

function setLevel(volume: number): void {
  wanted = volume;
  backend.setVolume(volume).catch(report).finally(() => {
    if (wanted === volume) wanted = null;
  });
}

const stepVolume = (step: number, current: number): void => setLevel(Math.max(0, Math.min(100, (wanted ?? current) + step)));

function toggleRomanize(on: boolean): void {
  backend
    .updateSettings({ romanize: on })
    // Said out loud: most songs have nothing to romanize, and most views no lyrics.
    .then(() => toast(on ? 'Romanized lyrics on' : 'Romanized lyrics off'))
    .catch(report);
}

const openPlaylist = () => (app.route.view === 'playlist' ? app.playlists?.find((p) => p.uri === app.route.uri) : undefined);

/** A key pressed on its own (Shift allowed). Returns whether it did something. */
function plainKey(event: KeyboardEvent, { playback, settings }: Snapshot): boolean {
  const key = event.key.toLowerCase();
  // The arrows belong to what uses them (lists, sliders, fields); anywhere else they seek and set the volume.
  // The lyrics view has its own arrows.
  const bare = !usesArrows(document.activeElement) && app.route.view !== 'lyrics';
  if (bare && (key === 'arrowleft' || key === 'arrowright') && playback.track) {
    const to = positionAt(playback.position, Date.now()) + (key === 'arrowright' ? 5000 : -5000);
    backend.seek(Math.max(0, Math.min(playback.track.durationMs || to, to))).catch(report);
  } else if (bare && (key === 'arrowup' || key === 'arrowdown')) stepVolume(key === 'arrowup' ? 5 : -5, playback.volume);
  else if (key === '+' || key === '=') stepVolume(5, playback.volume);
  else if (key === '-') stepVolume(-5, playback.volume);
  // The rest switch or jump, so a held key acts once.
  else if (event.repeat) return false;
  else if (key === 't') toggleRomanize(!settings.romanize);
  else if (key === 'f' && event.shiftKey) toggleFullscreen();
  else if (key === 'l' && event.shiftKey) {
    if (!playback.track) return false;
    void toggleLike(playback.track);
  } else if (key === 'l') navigate('liked');
  else if (key === 'a') {
    if (!playback.track) return false;
    choosePlaylist(playback.track, document.querySelector('[data-testid=add-to-playlist]'));
  } else if (key === 'c') void createPlaylist();
  else if (event.shiftKey && 'prd'.includes(key) && openPlaylist()) {
    // Shift+P, Shift+R and Shift+D act on the playlist that is open.
    const open = openPlaylist()!;
    if (key === 'p') void pinPlaylist(open, !open.pinned);
    else if (!open.editable) return false;
    else if (key === 'r') void renamePlaylist(open);
    else void deletePlaylist(open);
  } else if (event.shiftKey && key === 's' && app.route.view === 'album' && app.route.uri) {
    void backend.getAlbum(app.route.uri).then(({ album }) => album.saved !== null && saveAlbum(album, !album.saved)).catch(report);
  }
  else if (key === 'n') backend.next().catch(report);
  else if (key === 'p') backend.previous().catch(report);
  else if (key === 'm') setLevel(muteTarget(wanted ?? playback.volume));
  else if (key === 's') backend.setShuffle(nextShuffle[playback.shuffle]).catch(report);
  else if (key === 'r') backend.setRepeat(nextRepeat[playback.repeat]).catch(report);
  else if (key === '/') toggleSearch();
  else if (key === '?') {
    navigate('settings');
    app.keysFocus++;
  } else if (key === 'v') {
    const uri = event.shiftKey ? playback.track?.artists[0]?.uri : playback.track?.album.uri;
    if (!uri) return false;
    navigate(event.shiftKey ? 'artist' : 'album', uri);
  } else if (screen.immersive) return false; // no side panel to show there
  else if (key === 'q') toggleQueue();
  else if (key === '\\') togglePanel();
  else return false;
  return true;
}

export function shortcut(event: KeyboardEvent): void {
  if (event.key === 'Tab') pointed = false;
  const snapshot = app.snapshot;
  const command = event.metaKey || event.ctrlKey;
  const key = event.key.toLowerCase();
  if (event.defaultPrevented || app.dialog || app.menu || (app.quickJump && !(command && key === 'p')) || !snapshot || snapshot.auth.state !== 'signedIn') return;
  // macOS's own full screen chord belongs to the View menu, not to ⌘F's search.
  if (event.metaKey && event.ctrlKey && key === 'f') return;
  if (command && (key === 'f' || key === 'k')) toggleSearch();
  else if (command && key === 'l') toggleLyrics();
  else if (command && key === ',') navigate('settings');
  else if (command && key === 'p') app.quickJump = !app.quickJump;
  else if (typing(event.target)) return;
  else if (command && key === 'arrowleft') backend.previous().catch(report);
  else if (command && key === 'arrowright') backend.next().catch(report);
  else if (command && (key === 'arrowup' || key === 'arrowdown')) {
    stepVolume(key === 'arrowup' ? 5 : -5, snapshot.playback.volume);
  } else if (command && key === '[') back();
  else if (command && key === ']') forward();
  else if (key === 'escape') leave();
  else if (key === 'f' && !command && !event.altKey && !event.shiftKey && app.route.view === 'lyrics') {
    if (screen.immersive) exitImmersive();
    else enterImmersive();
  }
  else if (key === ' ' && !command) {
    // A button reached with the keyboard keeps Space; one just clicked does not.
    if (event.target instanceof HTMLButtonElement && !pointed) return;
    if (!event.repeat) togglePlay();
  } else if (command || event.altKey || !plainKey(event, snapshot)) return;
  event.preventDefault();
}
