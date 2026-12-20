// URL parameters that drive the sample-data mode (and the initial view).
import { viewName, errors } from './backend/schema';
import type { Uri, ViewName } from './backend/types';

export const SCENARIOS = [
  'default', 'signedOut', 'noClientId', 'offline', 'empty', 'loading', 'error',
  'large', 'noLyrics', 'plainLyrics', 'lineLyrics', 'instrumental', 'cjk', 'longText',
] as const;
export type Scenario = (typeof SCENARIOS)[number];

export interface Params {
  view: ViewName;
  uri: Uri | null;
  /** Start position in ms. */
  t: number | null;
  paused: boolean;
  scenario: Scenario;
  /** A stand-in for the Canvas clip: a path on this origin. */
  clip: string | null;
}

export function parseParams(search: string): Params {
  const q = new URLSearchParams(search);
  const view = q.get('view');
  const scenario = q.get('scenario') as Scenario;
  const t = Number(q.get('t') ?? NaN);
  return {
    view: errors(viewName, view).length ? 'home' : (view as ViewName),
    uri: q.get('uri'),
    t: Number.isFinite(t) && t >= 0 ? t : null,
    paused: q.get('paused') === '1',
    scenario: SCENARIOS.includes(scenario) ? scenario : 'default',
    clip: q.get('clip')?.startsWith('/') ? q.get('clip') : null,
  };
}
