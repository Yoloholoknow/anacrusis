import { describe, expect, it, vi } from 'vitest';
import commands from '../fixtures/contract/commands.json';

const invoke = vi.fn((..._args: unknown[]) => Promise.resolve(null));
const listen = vi.fn((..._args: unknown[]) => Promise.resolve(() => {}));
vi.mock('@tauri-apps/api/core', () => ({ invoke: (...a: unknown[]) => invoke(...a) }));
vi.mock('@tauri-apps/api/event', () => ({ listen: (...a: unknown[]) => listen(...a) }));

const { createTauriBackend } = await import('../src/lib/backend/tauri');

const snake = (name: string) => name.replace(/[A-Z]/g, (c) => `_${c.toLowerCase()}`);

describe('tauri backend', () => {
  it('invokes every contract command with the contract argument names', async () => {
    const backend = createTauriBackend() as unknown as Record<string, (...a: unknown[]) => unknown>;
    for (const [method, args] of Object.entries(commands as Record<string, string[]>)) {
      invoke.mockClear();
      await backend[method](...args);
      const [name, payload] = invoke.mock.calls[0];
      expect(name).toBe(snake(method));
      expect(Object.keys((payload as object) ?? {})).toEqual(args);
    }
  });

  it('asks for the snapshot only once the listeners are registered', async () => {
    let registered!: (stop: () => void) => void;
    listen.mockImplementationOnce(() => new Promise<() => void>((resolve) => (registered = resolve)));
    const backend = createTauriBackend();
    backend.on('playback', () => {});
    invoke.mockClear();
    const snapshot = backend.getSnapshot();
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(invoke).not.toHaveBeenCalled();
    registered(() => {});
    await snapshot;
    expect(invoke).toHaveBeenCalledOnce();
  });

  it('sends whole, in-range numbers and rejects with a BackendError', async () => {
    const backend = createTauriBackend();
    invoke.mockClear();
    await backend.seek(61_234.56);
    await backend.setVolume(105);
    expect(invoke.mock.calls.map((c) => c[1])).toEqual([{ positionMs: 61_235 }, { percent: 100 }]);
    invoke.mockImplementationOnce(() => Promise.reject('command not found'));
    await expect(backend.pause()).rejects.toEqual({ code: 'internal', message: 'command not found' });
  });

  it('rounds every other number the engine reads as an integer', async () => {
    const backend = createTauriBackend();
    invoke.mockClear();
    await backend.setLyricsOffset('u', -250.4);
    await backend.play({ contextUri: 'c', uris: null, offsetUri: null, offsetIndex: 2.2, positionMs: -5 });
    await backend.getLikedTracks(0.4, 49.6);
    await backend.getPlaylistTracks('u', -1, 100);
    await backend.reorderPlaylist('u', 1.4, 2.6);
    await backend.skipToQueueIndex(0.9);
    await backend.updateSettings({ volume: 33.6 });
    await backend.updateSettings({ romanize: true });
    expect(invoke.mock.calls.map((c) => c[1])).toEqual([
      { uri: 'u', offsetMs: -250 },
      { request: { contextUri: 'c', uris: null, offsetUri: null, offsetIndex: 2, positionMs: 0 } },
      { offset: 0, limit: 50 },
      { uri: 'u', offset: 0, limit: 100 },
      { uri: 'u', from: 1, to: 3 },
      { index: 1 },
      { patch: { volume: 34 } },
      { patch: { romanize: true } },
    ]);
  });

  it('listens on the namespaced event and hands over the payload', async () => {
    const seen: unknown[] = [];
    createTauriBackend().on('position', (p) => seen.push(p));
    expect(listen.mock.calls.at(-1)![0]).toBe('anacrusis:position');
    (listen.mock.calls.at(-1)![1] as (e: unknown) => void)({ payload: 7 });
    expect(seen).toEqual([7]);
  });

  it('a failed subscription is reported, not left as an unhandled rejection', async () => {
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
    listen.mockImplementationOnce(() => Promise.reject(new Error('no ipc')));
    const stop = createTauriBackend().on('queue', () => {});
    stop();
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(warn).toHaveBeenCalledOnce();
    warn.mockRestore();
  });
});
