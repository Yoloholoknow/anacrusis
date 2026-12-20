// Original sample data for the browser-only mock: invented artists, titles and
// lyrics, and gradient cover art drawn as SVG. No network.
import type { Album, Artist, ArtistRef, LyricLine, Playlist, Track, Word } from './types';

const hash = (s: string): number => [...s].reduce((h, c) => (Math.imul(h, 31) + c.charCodeAt(0)) >>> 0, 7);

// [ground, deep, accent, light]: muted enough that white text reads over a blur of any of them.
const PALETTES = [
  ['#e07a5f', '#3d1e3a', '#f2cc8f', '#f4f1de'],
  ['#1f6f78', '#0b2027', '#f0a868', '#e9f5db'],
  ['#3a506b', '#0b132b', '#5bc0be', '#eaf2ef'],
  ['#c44536', '#2b0f16', '#e8b04b', '#f7ede2'],
  ['#6d597a', '#1f1a38', '#eaac8b', '#f6e7d8'],
  ['#588157', '#132a13', '#dda15e', '#fefae0'],
  ['#d9a441', '#43281c', '#9e2a2b', '#fff3d6'],
  ['#457b9d', '#14213d', '#e63946', '#f1faee'],
  ['#b56576', '#355070', '#ffcdb2', '#fff1e6'],
  ['#d8d2c4', '#22223b', '#c8553d', '#fbf8f1'],
];

type Palette = string[];
const circle = (x: number, y: number, r: number, fill: string, extra = '') =>
  `<circle cx="${x}" cy="${y}" r="${r}" fill="${fill}" ${extra}/>`;
const path = (d: string, fill: string, extra = '') => `<path d="${d}" fill="${fill}" ${extra}/>`;
const range = (n: number) => Array.from({ length: n }, (_, i) => i);

// Eight hand-composed sleeve layouts, so neighbouring covers never look alike.
const SLEEVES: ((p: Palette, h: number) => string)[] = [
  // Sun setting into water.
  ([, deep, accent, light], h) =>
    circle(50, 54, 24 + (h % 8), accent) +
    path('M0 62H100V100H0Z', deep) +
    range(6)
      .map((i) => `<rect x="${28 + i * 3}" y="${66 + i * 5}" width="${44 - i * 6}" height="1.6" rx=".8" fill="${i % 2 ? light : accent}" opacity="${0.9 - i * 0.12}"/>`)
      .join(''),
  // Ridge lines under a small moon.
  ([, deep, accent, light], h) =>
    circle(22 + (h % 56), 24, 9, light) +
    path('M0 66L24 42L42 60L64 34L100 68V100H0Z', accent, 'opacity=".75"') +
    path('M0 80L30 58L52 76L74 60L100 82V100H0Z', deep, 'opacity=".7"') +
    path('M0 92L40 76L68 90L100 78V100H0Z', deep),
  // Grooves spreading from a corner.
  ([, deep, accent, light], h) => {
    const x = h % 2 ? 100 : 0;
    return (
      range(9)
        .map((i) => circle(x, 100, 12 + i * 10, 'none', `stroke="${i % 3 ? light : deep}" stroke-width="${i % 3 ? 1.2 : 4}" opacity=".7"`))
        .join('') + circle(x ? 30 : 70, 28, 11, accent)
    );
  },
  // Quarter circles on a grid.
  ([ground, deep, accent, light], h) =>
    range(9)
      .map((i) => {
        const x = ((i % 3) * 100) / 3;
        const y = (Math.floor(i / 3) * 100) / 3;
        const turn = ((h >> i) % 4) * 90;
        const fill = [deep, accent, light, ground][(h + i * 7) % 4];
        return `<g transform="translate(${x} ${y}) rotate(${turn} 16.67 16.67)">${path('M0 0H33.4A33.4 33.4 0 0 1 0 33.4Z', fill)}</g>`;
      })
      .join(''),
  // Swell.
  ([, deep, accent, light]) =>
    [accent, light, accent, deep, deep]
      .map((fill, i) => {
        const y = 34 + i * 13;
        return path(`M0 ${y}C20 ${y - 16} 36 ${y + 14} 56 ${y}S86 ${y - 14} 100 ${y - 2}V100H0Z`, fill, `opacity="${i === 4 ? 1 : 0.8}"`);
      })
      .join(''),
  // Doorways.
  ([, deep, accent, light]) =>
    [accent, deep, light, deep]
      .map((fill, i) => {
        const r = 34 - i * 8;
        return path(`M${50 - r} 100V52A${r} ${r} 0 0 1 ${50 + r} 52V100Z`, fill);
      })
      .join('') + circle(50, 55, 4, accent),
  // Soft lights.
  ([, deep, accent, light], h) =>
    `<defs><radialGradient id="o"><stop offset="0" stop-color="${light}"/><stop offset=".45" stop-color="${accent}"/>` +
    `<stop offset="1" stop-color="${accent}" stop-opacity="0"/></radialGradient></defs>` +
    circle(30 + (h % 24), 36, 42, 'url(#o)') +
    circle(78, 80, 34, 'url(#o)', 'opacity=".6"') +
    `<rect x="8" y="8" width="84" height="84" fill="none" stroke="${light}" stroke-width=".7" opacity=".7"/>` +
    `<rect x="14" y="83" width="26" height="2.4" fill="${deep}"/>`,
  // Cut paper.
  ([, deep, accent, light], h) =>
    path('M0 100L100 0V100Z', deep) +
    circle(50, 50, 26, accent) +
    path('M24 50A26 26 0 0 0 76 50Z', light, `transform="rotate(${-45 + (h % 2) * 180} 50 50)"`),
];

function svgUrl([ground, deep]: Palette, body: string): string {
  const svg =
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100">` +
    `<defs><linearGradient id="g" x1="0" y1="0" x2=".4" y2="1"><stop offset="0" stop-color="${ground}"/>` +
    `<stop offset="1" stop-color="${deep}"/></linearGradient></defs><rect width="100" height="100" fill="url(#g)"/>${body}</svg>`;
  return `data:image/svg+xml,${encodeURIComponent(svg)}`;
}

export function cover(seed: string): string {
  const h = hash(seed);
  const palette = PALETTES[(h >>> 4) % PALETTES.length];
  return svgUrl(palette, SLEEVES[h % SLEEVES.length](palette, h >>> 8));
}

/** Stand-in artist photo: a performer under stage light, so artists never read as album sleeves. */
export function portrait(seed: string): string {
  const h = hash(seed);
  const palette = PALETTES[(h >>> 4) % PALETTES.length];
  const [, deep, accent, light] = palette;
  const x = 40 + (h % 21);
  const shade = '#0d0b14';
  const hair = [
    circle(x, 39, 19, shade),
    path(`M${x - 21} 78C${x - 24} 36 ${x - 14} 21 ${x} 21S${x + 24} 36 ${x + 21} 78Z`, shade),
    circle(x, 23, 9, shade),
    path(`M${x - 17} 38C${x - 16} 20 ${x + 14} 19 ${x + 17} 34L${x + 29} 38Z`, shade),
  ][(h >>> 9) % 4];
  const beam = (from: number, to: number, fill: string) => path(`M${from} -4L${to - 22} 104H${to + 22}Z`, fill, 'opacity=".2"');
  return svgUrl(
    palette,
    beam(8, 70, light) +
      beam(96, 34, accent) +
      circle(x, 44, 33, light, 'opacity=".16"') +
      hair +
      circle(x, 41, 15, deep) +
      path(`M${x - 6} 52H${x + 6}V66H${x - 6}Z`, deep) +
      path(`M${x - 38} 104C${x - 36} 74 ${x - 18} 64 ${x} 64S${x + 36} 74 ${x + 38} 104Z`, shade) +
      path(`M${x + 14} 66C${x + 28} 72 ${x + 37} 84 ${x + 38} 104`, 'none', `stroke="${accent}" stroke-width="1.4" opacity=".8"`),
  );
}

const ARTISTS = [
  'Paper Lanterns', 'Mira Holt', 'The Quiet Arcade', 'Saltwater Radio', 'Juno Vale', 'Copper Orchard', 'Northbound Sleepers', 'Ines Carver',
];
const ALBUMS = [
  'Night Ferry', 'Glasshouse', 'Small Hours', 'Tidal Maps', 'Amber Static', 'Orchard Rows', 'Last Train North', 'Soft Machinery',
  'Harbour Lights', 'Paper Weather', 'Long Exposure', 'Second Summer',
];
const WORDS_A = ['Harbour', 'Slow', 'Velvet', 'Silver', 'Northern', 'Paper', 'Amber', 'Hollow', 'Distant', 'Golden', 'Winter', 'Quiet'];
const WORDS_B = ['Lights', 'Tide', 'Static', 'Signal', 'Rooms', 'Motorway', 'Gardens', 'Letters', 'Weather', 'Echo', 'Window'];
const CJK_TITLES = ['夜の灯台', '雨上がりの街', '月光下的河', '春天的信', '새벽의 바다', '작은 별자리', '風のかたち', '晚风'];
const CJK_ARTISTS = ['灯りの庭', '青い郵便局', '山间电台', '새벽공방'];
const LONG = ' (An Extended Meditation on Leaving the City Before Sunrise, Remastered Anniversary Edition) [feat. The Very Long Named Chamber Ensemble of the Northern Coast]';

export interface Catalogue {
  artists: Artist[];
  albums: Album[];
  tracks: Track[];
  albumTracks: Map<string, Track[]>;
  playlists: Playlist[];
  playlistTracks: Map<string, Track[]>;
  liked: string[];
}

export function catalogue(scenario: string): Catalogue {
  const cjk = scenario === 'cjk';
  const long = scenario === 'longText' ? LONG : '';
  const large = scenario === 'large';
  const artists: Artist[] = (cjk ? CJK_ARTISTS : ARTISTS).map((name, i) => ({
    uri: `spotify:artist:a${i}`, name: name + (long ? ' & ' + ARTISTS[(i + 3) % ARTISTS.length] + ' Orchestral Collective' : ''),
    coverUrl: portrait(name), followed: true,
  }));
  const ref = (a: Artist): ArtistRef => ({ uri: a.uri, name: a.name });
  const albums: Album[] = ALBUMS.map((name, i) => ({
    uri: `spotify:album:b${i}`, name: (cjk ? CJK_TITLES[(i + 2) % CJK_TITLES.length] : name) + long,
    artists: [ref(artists[i % artists.length])], coverUrl: cover(name), year: 2018 + (i % 8), trackCount: 10, saved: i < 8,
  }));
  const albumTracks = new Map<string, Track[]>();
  const total = large ? 10_000 : 120;
  const tracks: Track[] = Array.from({ length: total }, (_, i) => {
    const album = albums[i % albums.length];
    const title = cjk
      ? CJK_TITLES[i % CJK_TITLES.length]
      : `${WORDS_A[(i * 5) % WORDS_A.length]} ${WORDS_B[(i * 3 + (i >> 4)) % WORDS_B.length]}`;
    const extra = i % 9 === 4 ? [ref(artists[(i + 2) % artists.length])] : [];
    const track: Track = {
      uri: `spotify:track:t${i}`, title: title + long, artists: [...album.artists, ...extra],
      album: { uri: album.uri, name: album.name }, durationMs: 168_000 + (hash(`d${i}`) % 90) * 1000,
      coverUrl: album.coverUrl, explicit: i % 11 === 3, playable: i % 37 !== 36, liked: null,
      addedAt: new Date(Date.UTC(2026, 10, 30) - i * 7_200_000).toISOString(),
    };
    if (i < 120) albumTracks.set(album.uri, [...(albumTracks.get(album.uri) ?? []), track]);
    return track;
  });
  const names = ['Late Drive', 'Focus Water', 'Sunday Kitchen', 'Rainy Platform', 'Run Faster', 'Deep Night', 'Coast Road', 'New Finds',
    'Porch Radio', 'Night Bus', 'Early Trains', 'Soft Focus', 'Long Drive Home', 'Window Seat', 'Low Tide', 'Kitchen Floor'];
  const playlistTracks = new Map<string, Track[]>();
  const playlists: Playlist[] = Array.from({ length: large ? 500 : names.length }, (_, i) => {
    const uri = `spotify:playlist:p${i}`;
    const items = Array.from({ length: i === 0 ? 40 : 12 + ((i * 7) % 25) }, (_, k) => tracks[(i * 13 + k * 7) % 120]);
    playlistTracks.set(uri, items);
    return {
      uri, name: (i < names.length ? names[i] : `${names[i % names.length]} ${i}`) + long,
      description: i % 2 ? '' : 'Songs for the long way home.' + long, owner: i === 3 ? 'northbound' : 'you',
      trackCount: items.length, coverUrl: cover(`${names[i % names.length]} #${i}`), editable: i !== 3, followed: true, pinned: false,
    };
  });
  return { artists, albums, tracks, albumTracks, playlists, playlistTracks, liked: tracks.filter((_, i) => large || i % 2 === 0).map((t) => t.uri) };
}

const ENGLISH = [
  'Streetlights folding into the rain', 'I kept your map inside my coat', 'Every window hums a different name',
  'And the harbour keeps the last boat', 'Hold on to the morning (hold on)', 'We were never as lost as we seemed',
  'Paper lanterns over the water', 'Carry me back through the dream', 'Slow, slow, the tide is turning',
  'Somewhere a radio plays our song', 'I will leave the porch light burning', 'Even if the night runs long',
];

// [segment, romanized segment] pairs.
const CJK: [string, string][][] = [
  [['夜の', 'yoru no '], ['海に', 'umi ni '], ['灯る', 'tomoru '], ['ひかり', 'hikari']],
  [['君の', 'kimi no '], ['声が', 'koe ga '], ['聞こえる', 'kikoeru']],
  [['月光', 'yuèguāng '], ['落在', 'luò zài '], ['河面', 'hémiàn '], ['上', 'shàng']],
  [['我们', 'wǒmen '], ['慢慢', 'mànman '], ['走回家', 'zǒu huíjiā']],
  [['새벽 ', 'saebyeok '], ['바다에 ', 'badae '], ['별이 ', 'byeori '], ['내려', 'naeryeo']],
  [['조용히 ', 'joyonghi '], ['너를 ', 'neoreul '], ['불러', 'bulleo']],
];

/** Lines every ~4 s from 4 s, with a long instrumental gap now and then. */
export function lyricLines(cjk: boolean, durationMs: number, wordSynced: boolean): LyricLine[] {
  const lines: LyricLine[] = [];
  const end = durationMs / 1000 - 6;
  let at = 4;
  for (let i = 0; at < end; i++) {
    const pairs: [string, string][] = cjk
      ? CJK[i % CJK.length]
      : ENGLISH[i % ENGLISH.length].split(' ').map((w, k, all) => [k < all.length - 1 ? `${w} ` : w, ''] as [string, string]);
    const length = 3 + (i % 3) * 0.5;
    const weight = pairs.reduce((n, [s]) => n + s.length, 0);
    let cursor = at;
    const spans = pairs.map(([text, roman]) => {
      const span = (length * text.length) / weight;
      const timed = { text, roman, start: cursor, end: cursor + span };
      cursor += span;
      return timed;
    });
    const words: Word[] = wordSynced ? spans.map(({ text, start, end }) => ({ text, start, end })) : [];
    lines.push({
      start: at,
      end: at + length,
      text: pairs.map(([s]) => s).join(''),
      words,
      romanized: cjk
        ? {
            text: pairs.map(([, r]) => r).join(''),
            words: wordSynced ? spans.map(({ roman, start, end }) => ({ text: roman, start, end })) : [],
          }
        : null,
    });
    at += length + (i % 8 === 7 ? 9 : 0.6);
  }
  return lines;
}

export const plainText = (): string => ENGLISH.map((l, i) => (i % 4 === 3 ? `${l}\n` : l)).join('\n');
