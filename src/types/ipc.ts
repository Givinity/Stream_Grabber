/** IPC contracts mirrored by src-tauri/src/ipc.rs. */

export type DownloadStatus =
  | 'Queued'
  | 'Downloading'
  | 'PostProcessing'
  | 'Paused'
  | 'Completed'
  | 'Failed';

export type IpcErrorCode =
  | 'INVALID_URL'
  | 'BINARY_MISSING'
  | 'MEDIA_UNAVAILABLE'
  | 'NETWORK'
  | 'PERMISSION_DENIED'
  | 'DISK_FULL'
  | 'INVALID_STATE'
  | 'NOT_FOUND'
  | 'STORAGE'
  | 'CONFIGURATION'
  | 'PROCESS'
  | 'INTERNAL';

export type ErrorCategory =
  | 'input'
  | 'dependency'
  | 'availability'
  | 'network'
  | 'filesystem'
  | 'state'
  | 'storage'
  | 'process'
  | 'internal';

export interface IpcError {
  code: IpcErrorCode;
  category: ErrorCategory;
  message: string;
}

export interface FormatInfo {
  formatId: string;
  ext: string;
  resolution: string | null;
  filesize: number | null;
  vcodec: string | null;
  acodec: string | null;
}

export interface VideoMeta {
  id: string;
  title: string;
  uploader: string | null;
  durationSeconds: number | null;
  thumbnailUrl: string | null;
  webpageUrl: string;
  formats: FormatInfo[];
}

export interface DownloadRequest {
  url: string;
  title: string;
  thumbnailUrl: string | null;
  formatSpec: string;
  sectionRange: string | null;
  outputDir: string;
}

export interface DownloadSettings {
  outputDir: string;
  proxy: string;
  cookiesPath: string;
  maxConcurrent: number;
}

export interface DownloadTask extends DownloadRequest {
  id: string;
  filePath: string | null;
  status: DownloadStatus;
  downloadedBytes: number;
  totalBytes: number;
  errorMessage: string | null;
  createdAt: number;
  updatedAt: number;
}

export interface DownloadProgress {
  id: string;
  downloadedBytes: number;
  totalBytes: number;
  speed: number | null;
  eta: number | null;
  percent: number | null;
}

export interface DownloadStatusEvent {
  id: string;
  status: DownloadStatus;
  errorMessage: string | null;
  filePath: string | null;
}

export interface BinariesStatus {
  ytDlpReady: boolean;
  ffmpegReady: boolean;
  message: string;
}

export interface IpcCommands {
  fetch_metadata: (url: string) => Promise<VideoMeta>;
  enqueue_download: (request: DownloadRequest) => Promise<string>;
  pause_download: (taskId: string) => Promise<void>;
  resume_download: (taskId: string) => Promise<void>;
  cancel_download: (taskId: string, deleteFiles: boolean) => Promise<void>;
  get_downloads: () => Promise<DownloadTask[]>;
  check_binaries: () => Promise<BinariesStatus>;
  update_yt_dlp: () => Promise<string>;
  get_settings: () => Promise<DownloadSettings>;
  save_settings: (settings: DownloadSettings) => Promise<DownloadSettings>;
}

export const IPC_EVENTS = {
  progress: 'download:progress',
  status: 'download:status',
  binariesStatus: 'binaries:status',
} as const;

export type IpcEventPayloads = {
  [IPC_EVENTS.progress]: DownloadProgress;
  [IPC_EVENTS.status]: DownloadStatusEvent;
  [IPC_EVENTS.binariesStatus]: BinariesStatus;
};
