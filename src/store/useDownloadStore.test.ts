import { describe, expect, it, vi } from 'vitest';

import { createDownloadStore, type IpcClient } from './useDownloadStore';
import type { DownloadTask } from '../types/ipc';

const task: DownloadTask = {
  id: 'task-1',
  url: 'https://example.test/video',
  title: 'Demo',
  thumbnailUrl: null,
  formatSpec: 'best',
  sectionRange: null,
  outputDir: '/tmp/videos',
  filePath: null,
  status: 'Queued',
  downloadedBytes: 0,
  totalBytes: 1000,
  errorMessage: null,
  createdAt: 1,
  updatedAt: 1,
};

function fakeClient(overrides: Partial<IpcClient> = {}) {
  return {
    invoke: vi.fn(async (command: string) => (command === 'get_downloads' ? [task] : 'task-2')),
    listen: vi.fn(async () => vi.fn()),
    ...overrides,
  } as IpcClient;
}

describe('useDownloadStore', () => {
  it('loads tasks and applies progress/status events immutably', async () => {
    const store = createDownloadStore(fakeClient());

    await store.getState().loadDownloads();
    store.getState().applyProgress({
      id: 'task-1',
      downloadedBytes: 500,
      totalBytes: 1000,
      speed: 100,
      eta: 5,
      percent: 50,
    });
    store.getState().applyStatus({
      id: 'task-1',
      status: 'Completed',
      errorMessage: null,
      filePath: '/tmp/videos/demo.mp4',
    });

    expect(store.getState().tasks[0]).toMatchObject({
      downloadedBytes: 500,
      status: 'Completed',
      filePath: '/tmp/videos/demo.mp4',
    });
    expect(store.getState().progressById['task-1'].percent).toBe(50);
  });

  it('registers all event listeners once and cleans them up', async () => {
    const unlisten = vi.fn();
    const client = fakeClient({ listen: vi.fn(async () => unlisten) });
    const store = createDownloadStore(client);

    const cleanup = await store.getState().startEventListeners();
    await store.getState().startEventListeners();
    cleanup();
    cleanup();

    expect(client.listen).toHaveBeenCalledTimes(3);
    expect(unlisten).toHaveBeenCalledTimes(3);
    expect(store.getState().listenersActive).toBe(false);
  });

  it('uses Tauri camelCase argument names for commands', async () => {
    const client = fakeClient();
    const store = createDownloadStore(client);

    await store.getState().pauseDownload('task-1');
    await store.getState().cancelDownload('task-1', true);

    expect(client.invoke).toHaveBeenCalledWith('pause_download', { taskId: 'task-1' });
    expect(client.invoke).toHaveBeenCalledWith('cancel_download', {
      taskId: 'task-1',
      deleteFiles: true,
    });
  });
});
