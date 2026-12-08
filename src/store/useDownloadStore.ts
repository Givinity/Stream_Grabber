import { create } from 'zustand';
import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';

import {
  IPC_EVENTS,
  type BinariesStatus,
  type DownloadProgress,
  type DownloadRequest,
  type DownloadStatusEvent,
  type DownloadTask,
  type DownloadSettings,
  type IpcEventPayloads,
  type VideoMeta,
} from '../types/ipc';
import { getErrorMessage } from '../utils/errors';

export type DownloadProgressState = DownloadProgress & { updatedAt: number };

export interface DownloadStore {
  tasks: DownloadTask[];
  progressById: Record<string, DownloadProgressState>;
  binariesStatus: BinariesStatus | null;
  settings: DownloadSettings;
  loading: boolean;
  error: string | null;
  listenersActive: boolean;
  loadDownloads: () => Promise<void>;
  fetchMetadata: (url: string) => Promise<VideoMeta>;
  enqueueDownload: (request: DownloadRequest) => Promise<string>;
  pauseDownload: (taskId: string) => Promise<void>;
  resumeDownload: (taskId: string) => Promise<void>;
  cancelDownload: (taskId: string, deleteFiles: boolean) => Promise<void>;
  checkBinaries: () => Promise<BinariesStatus>;
  updateYtDlp: () => Promise<string>;
  loadSettings: () => Promise<DownloadSettings>;
  saveSettings: (settings: DownloadSettings) => Promise<DownloadSettings>;
  startEventListeners: () => Promise<() => void>;
  applyProgress: (payload: DownloadProgress) => void;
  applyStatus: (payload: DownloadStatusEvent) => void;
  reset: () => void;
}

export interface IpcClient {
  invoke: <T>(command: string, args?: Record<string, unknown>) => Promise<T>;
  listen: <K extends keyof IpcEventPayloads>(
    event: K,
    handler: (payload: IpcEventPayloads[K]) => void,
  ) => Promise<UnlistenFn>;
}

const tauriClient: IpcClient = {
  invoke: <T>(command: string, args?: Record<string, unknown>) => invoke<T>(command, args),
  listen: async (event, handler) => {
    const unlisten = await listen<IpcEventPayloads[typeof event]>(
      event,
      ({ payload }) => handler(payload),
    );
    return unlisten;
  },
};

const initialState = {
  tasks: [] as DownloadTask[],
  progressById: {} as Record<string, DownloadProgressState>,
  binariesStatus: null as BinariesStatus | null,
  settings: { outputDir: '', proxy: '', cookiesPath: '', maxConcurrent: 3 } as DownloadSettings,
  loading: false,
  error: null as string | null,
  listenersActive: false,
};

function replaceTask(tasks: DownloadTask[], id: string, update: Partial<DownloadTask>): DownloadTask[] {
  return tasks.map((task) => (task.id === id ? { ...task, ...update } : task));
}

export function createDownloadStore(client: IpcClient = tauriClient) {
  let eventCleanup: (() => void) | null = null;

  return create<DownloadStore>((set, get) => ({
    ...initialState,

    loadDownloads: async () => {
      set({ loading: true, error: null });
      try {
        const tasks = await client.invoke<DownloadTask[]>('get_downloads');
        set({ tasks, loading: false });
      } catch (error) {
        set({ loading: false, error: getErrorMessage(error) });
        throw error;
      }
    },

    fetchMetadata: (url) => client.invoke<VideoMeta>('fetch_metadata', { url }),

    loadSettings: async () => {
      const settings = await client.invoke<DownloadSettings>('get_settings');
      set({ settings });
      return settings;
    },

    saveSettings: async (settings) => {
      const saved = await client.invoke<DownloadSettings>('save_settings', { settings });
      set({ settings: saved });
      return saved;
    },

    enqueueDownload: async (request) => {
      set({ error: null });
      try {
        const taskId = await client.invoke<string>('enqueue_download', { request });
        await get().loadDownloads();
        return taskId;
      } catch (error) {
        set({ error: getErrorMessage(error) });
        throw error;
      }
    },

    pauseDownload: async (taskId) => {
      await client.invoke<void>('pause_download', { taskId });
    },

    resumeDownload: async (taskId) => {
      await client.invoke<void>('resume_download', { taskId });
    },

    cancelDownload: async (taskId, deleteFiles) => {
      await client.invoke<void>('cancel_download', { taskId, deleteFiles });
      set((state) => ({
        tasks: state.tasks.filter((task) => task.id !== taskId),
        progressById: Object.fromEntries(
          Object.entries(state.progressById).filter(([id]) => id !== taskId),
        ),
      }));
    },

    checkBinaries: async () => {
      const status = await client.invoke<BinariesStatus>('check_binaries');
      set({ binariesStatus: status });
      return status;
    },

  updateYtDlp: async () => {
    const path = await client.invoke<string>('update_yt_dlp');
    await get().checkBinaries();
    return path;
  },

    startEventListeners: async () => {
      if (eventCleanup) return eventCleanup;

      const unlistenProgress = await client.listen(IPC_EVENTS.progress, (payload) =>
        get().applyProgress(payload),
      );
      const unlistenStatus = await client.listen(IPC_EVENTS.status, (payload) =>
        get().applyStatus(payload),
      );
      const unlistenBinaries = await client.listen(IPC_EVENTS.binariesStatus, (payload) =>
        set({ binariesStatus: payload }),
      );

      let active = true;
      eventCleanup = () => {
        if (!active) return;
        active = false;
        unlistenProgress();
        unlistenStatus();
        unlistenBinaries();
        eventCleanup = null;
        set({ listenersActive: false });
      };
      set({ listenersActive: true });
      return eventCleanup;
    },

    applyProgress: (payload) => {
      set((state) => ({
        progressById: {
          ...state.progressById,
          [payload.id]: { ...payload, updatedAt: Date.now() },
        },
        tasks: replaceTask(state.tasks, payload.id, {
          downloadedBytes: payload.downloadedBytes,
          totalBytes: payload.totalBytes,
        }),
      }));
    },

    applyStatus: (payload) => {
      set((state) => ({
        tasks: replaceTask(state.tasks, payload.id, {
          status: payload.status,
          errorMessage: payload.errorMessage,
          filePath: payload.filePath,
        }),
      }));
    },

    reset: () => {
      eventCleanup?.();
      set({ ...initialState });
    },
  }));
}

export const useDownloadStore = createDownloadStore();
