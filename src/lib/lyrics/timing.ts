// Timing maths for the lyrics screen. Pure, so it can be unit tested.
import type { LyricLine, Word } from '../backend/types';

/** The fill runs this far ahead of the audio so it never looks late (seconds). */
export const FILL_LEAD = 0.08;
/** A line becomes current, and scrolling starts, this far ahead (seconds). */
export const LINE_LEAD = 0.3;

const INTRO_GAP = 3;
const INTERLUDE_GAP = 6;

export const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

/** How far through [start, end] `t` is, 0..1. Zero-length spans flip at `start`. */
export function progress(start: number, end: number, t: number): number {
  if (end <= start) return t >= start ? 1 : 0;
  return clamp((t - start) / (end - start), 0, 1);
}

export interface Unit { text: string; start: number; end: number }
/** Units that must not wrap apart (the syllables of one word). */
export interface Group { units: Unit[]; background: boolean; space: boolean }

export type Row =
  | { kind: 'line'; start: number; end: number; line: LyricLine }
  | { kind: 'gap'; start: number; end: number };

const isMarker = (line: LyricLine) => /^[\s♪♫]*$/.test(line.text);

/** Lines plus rows for the intro and instrumental breaks. */
export function buildRows(lines: LyricLine[]): Row[] {
  const rows: Row[] = [];
  // lrc sheets mark breaks with an empty line; it only says when singing stopped.
  const sungLines = lines.filter((line) => !isMarker(line));
  if (sungLines.length && sungLines[0].start >= INTRO_GAP) rows.push({ kind: 'gap', start: 0, end: sungLines[0].start });
  let at = 0;
  sungLines.forEach((line, i) => {
    const next = sungLines[i + 1];
    at = lines.indexOf(line, at);
    const marker = lines[at + 1] && isMarker(lines[at + 1]) ? lines[at + 1] : undefined;
    const sung = line.words.reduce((max, w) => Math.max(max, w.end), 0);
    const known = line.end ?? (sung || null);
    const end = Math.max(known ?? marker?.start ?? next?.start ?? line.start + 5, sung);
    rows.push({ kind: 'line', start: line.start, end, line });
    const shortest = marker ? INTRO_GAP : INTERLUDE_GAP;
    if (next && (known !== null || marker) && next.start - end >= shortest)
      rows.push({ kind: 'gap', start: end, end: next.start });
  });
  return rows;
}

/** Index of the last row that has started, or -1. */
export function currentRow(rows: Row[], t: number): number {
  let lo = 0;
  let hi = rows.length;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (rows[mid].start <= t) lo = mid + 1;
    else hi = mid;
  }
  return lo - 1;
}

/** Han and kana may wrap between any two characters. */
const CJK = /[\u3040-\u30ff\u3400-\u9fff\uf900-\ufaff]/u;
/** Characters that may not start a line: small kana, long mark, closing punctuation. */
const CLINGS = /^[ぁぃぅぇぉっゃゅょァィゥェォッャュョー、。，．！？」』）,.!?)\s]+$/u;
const MAX_PIECE = 16;

/** Splits one timed segment into pieces that each fit on one visual line. */
function pieces(word: Word): Unit[] {
  const parts: string[] = [];
  for (const chunk of word.text.match(/\s*\S+\s*|\s+/g) ?? []) {
    let run = '';
    const flush = () => {
      if (run) parts.push(run);
      run = '';
    };
    for (const char of chunk) {
      if (CLINGS.test(char)) {
        if (run) run += char;
        else if (parts.length) parts[parts.length - 1] += char;
        else run = char;
      } else if (CJK.test(char)) {
        flush();
        run = char;
      } else {
        if (CJK.test(run) || [...run.trim()].length >= MAX_PIECE) flush();
        run += char;
      }
    }
    flush();
  }
  const total = parts.reduce((n, p) => n + p.trim().length, 0) || 1;
  let done = 0;
  return parts.map((text) => {
    const at = (n: number) => word.start + ((word.end - word.start) * n) / total;
    const unit = { text, start: at(done), end: at(done + text.trim().length) };
    done += text.trim().length;
    return unit;
  });
}

/** Parenthesis depth tracking: background vocals are whatever is inside. */
function depthTracker() {
  let depth = 0;
  return (text: string): boolean => {
    const opens = (text.match(/[(（]/g) ?? []).length;
    const closes = (text.match(/[)）]/g) ?? []).length;
    const inside = depth > 0 || opens > 0;
    depth = Math.max(0, depth + opens - closes);
    return inside;
  };
}

/** Words as sung, grouped so that only real word boundaries can wrap. */
export function toGroups(words: Word[]): Group[] {
  const groups: Group[] = [];
  const background = depthTracker();
  let joinable = false;
  for (const unit of words.flatMap(pieces)) {
    const space = /\s$/.test(unit.text);
    const text = unit.text.trim();
    if (!text) {
      const last = groups.at(-1);
      if (last) last.space = true;
      joinable = false;
      continue;
    }
    const inside = background(text);
    const last = groups.at(-1);
    if (/^\s/.test(unit.text) && last) {
      last.space = true;
      joinable = false;
    }
    const length = last?.units.reduce((n, u) => n + u.text.length, 0) ?? 0;
    if (joinable && last && !CJK.test(text) && last.background === inside && length + text.length <= MAX_PIECE + 4) {
      last.units.push({ ...unit, text });
      last.space = space;
    } else groups.push({ units: [{ ...unit, text }], background: inside, space });
    joinable = !space && !CJK.test(text);
  }
  return groups;
}

/** Splits an untimed line into main and parenthesised parts. */
export function splitBackground(text: string): { text: string; background: boolean }[] {
  return text
    .split(/([(（][^)）]*[)）]?)/)
    .filter(Boolean)
    .map((part) => ({ text: part, background: /^[(（]/.test(part) }));
}

/**
 * The displayed playback time. Position updates arrive about once a second with
 * some jitter, so small errors are absorbed by running slightly fast or slow
 * (never backwards); seeks and pauses are taken as they are.
 */
export function advanceClock(shown: number | null, target: number, playing: boolean, dt: number): number {
  if (shown === null || !playing || Math.abs(target - shown) > 0.35) return target;
  const error = target - (shown + dt);
  return shown + dt * (1 + clamp(error * 3, -0.5, 0.5));
}

export interface Spring { value: number; velocity: number }

/** One step of a critically damped spring (exact, so stable for any dt). */
export function springStep({ value, velocity }: Spring, target: number, dt: number, omega = 8): Spring {
  const x = value - target;
  const c = velocity + omega * x;
  const decay = Math.exp(-omega * dt);
  return { value: target + (x + c * dt) * decay, velocity: (velocity - omega * c * dt) * decay };
}
