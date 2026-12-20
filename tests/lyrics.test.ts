import { describe, expect, it } from 'vitest';
import type { LyricLine, Word } from '../src/lib/backend/types';
import {
  advanceClock, buildRows, currentRow, progress, splitBackground, springStep, toGroups,
} from '../src/lib/lyrics/timing';

const word = (text: string, start: number, end: number): Word => ({ text, start, end });
const line = (start: number, end: number | null, text: string, words: Word[] = []): LyricLine => ({
  start, end, text, words, romanized: null,
});
const texts = (words: Word[]) => toGroups(words).map((g) => g.units.map((u) => u.text).join('|'));

describe('progress', () => {
  it('runs from 0 to 1 across the span', () => {
    expect([0, 1, 2, 3, 4].map((t) => progress(1, 3, t))).toEqual([0, 0, 0.5, 1, 1]);
  });
  it('flips at the start of a zero-length span', () => {
    expect([progress(2, 2, 1.9), progress(2, 2, 2)]).toEqual([0, 1]);
  });
});

describe('rows', () => {
  it('adds dots for the intro and long breaks only', () => {
    const rows = buildRows([line(8, 11, 'a'), line(12, 15, 'b'), line(30, 33, 'c')]);
    expect(rows.map((r) => [r.kind, r.start, r.end])).toEqual([
      ['gap', 0, 8], ['line', 8, 11], ['line', 12, 15], ['gap', 15, 30], ['line', 30, 33],
    ]);
  });
  it('reads empty lrc lines as breaks and does not guess where untimed lines end', () => {
    const rows = buildRows([line(1, null, 'a'), line(20, null, ''), line(30, null, 'b')]);
    expect(rows.map((r) => [r.kind, r.start, r.end])).toEqual([['line', 1, 20], ['gap', 20, 30], ['line', 30, 35]]);
  });
  it('counts breaks between sung lines, whatever markers sit inside them', () => {
    const kinds = (lines: LyricLine[]) => buildRows(lines).map((r) => [r.kind, r.start, r.end]);
    expect(kinds([line(10, null, ''), line(11, null, 'a')])).toEqual([['gap', 0, 11], ['line', 11, 16]]);
    expect(kinds([line(1, 10, 'a'), line(30, null, '♪'), line(31, 33, 'b')])).toEqual([
      ['line', 1, 10], ['gap', 10, 31], ['line', 31, 33],
    ]);
  });
  it('keeps a line alive while its last word is still sung', () => {
    expect(buildRows([line(1, 2, 'a', [word('a', 1, 4)])])[0].end).toBe(4);
  });
  it('finds the current row', () => {
    const rows = buildRows([line(1, 2, 'a'), line(3, 4, 'b')]);
    expect([0, 1, 2.9, 3, 99].map((t) => currentRow(rows, t))).toEqual([-1, 0, 0, 1, 1]);
  });
});

describe('word grouping', () => {
  it('keeps syllables of a word together and wraps only at spaces', () => {
    expect(texts([word('try', 0, 1), word('na ', 1, 2), word('go', 2, 3)])).toEqual(['try|na', 'go']);
  });
  it('lets CJK wrap between characters, with proportional timing', () => {
    const groups = toGroups([word('夜の海', 0, 3)]);
    expect(groups.map((g) => g.units[0])).toEqual([
      { text: '夜', start: 0, end: 1 }, { text: 'の', start: 1, end: 2 }, { text: '海', start: 2, end: 3 },
    ]);
  });
  it('never starts a line with small kana or punctuation', () => {
    expect(texts([word('待って、', 0, 1)])).toEqual(['待っ', 'て、']);
  });
  it('splits a phrase segment into words', () => {
    expect(texts([word('one two ', 0, 6), word('three', 6, 8)])).toEqual(['one', 'two', 'three']);
  });
  it('loses no characters and keeps the spaces', () => {
    const words = [word('Hold ', 0, 1), word('on (hold ', 1, 2), word('on)', 2, 3), word(' 새벽 바다', 3, 4)];
    const back = toGroups(words).map((g) => g.units.map((u) => u.text).join('') + (g.space ? ' ' : '')).join('');
    expect(back).toBe(words.map((w) => w.text).join(''));
  });
  it('marks parenthesised background vocals', () => {
    const groups = toGroups([word('yes ', 0, 1), word('(oh ', 1, 2), word('no) ', 2, 3), word('go', 3, 4)]);
    expect(groups.map((g) => g.background)).toEqual([false, true, true, false]);
    expect(splitBackground('yes (oh no) go').map((p) => p.background)).toEqual([false, true, false]);
  });
});

describe('clock', () => {
  it('absorbs jitter without running backwards', () => {
    const next = advanceClock(10, 9.9, true, 0.016);
    expect(next).toBeGreaterThan(10);
    expect(next).toBeLessThan(10.016);
  });
  it('takes seeks and pauses as they are', () => {
    expect(advanceClock(10, 40, true, 0.016)).toBe(40);
    expect(advanceClock(10, 9.9, false, 0.016)).toBe(9.9);
    expect(advanceClock(null, 3, true, 0.016)).toBe(3);
  });
});

describe('spring', () => {
  it('eases to the target without overshooting, even with long frames', () => {
    for (const dt of [1 / 60, 0.1, 1]) {
      let s = { value: 0, velocity: 0 };
      for (let i = 0; i < 200; i++) {
        s = springStep(s, 100, dt);
        expect(s.value).toBeLessThanOrEqual(100.0001);
      }
      expect(s.value).toBeCloseTo(100, 3);
    }
  });
});
