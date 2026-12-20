import { parseParams } from '../params';
import { createMockBackend } from './mock';
import { createTauriBackend } from './tauri';
import type { Backend } from './types';

/** True in a build made for the app (see vite.config.ts). */
declare const __ANACRUSIS_REAL__: boolean;

/** Inside Tauri the backend is always the real one: the app never shows sample data. */
export function createBackend(host: object = window, search: string = window.location.search): Backend {
  return __ANACRUSIS_REAL__ || '__TAURI_INTERNALS__' in host ? createTauriBackend() : createMockBackend(parseParams(search));
}
