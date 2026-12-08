import { useState } from 'react';

import { useDownloadStore } from '../store/useDownloadStore';
import type { DownloadStatus, DownloadTask } from '../types/ipc';
import { ConfirmDialog } from './ModalDialog';

export interface DownloadItemProps {
  task: DownloadTask;
}

export function formatBytes(value: number): string {
  if (!Number.isFinite(value) || value <= 0) return '0 Б';
  const units = ['Б', 'КБ', 'МБ', 'ГБ', 'ТБ'];
  const index = Math.min(Math.floor(Math.log(value) / Math.log(1024)), units.length - 1);
  return `${(value / 1024 ** index).toFixed(index === 0 ? 0 : 1)} ${units[index]}`;
}

export function formatEta(seconds: number | null): string {
  if (seconds === null || !Number.isFinite(seconds) || seconds < 0) return '—';
  const rounded = Math.round(seconds);
  const minutes = Math.floor(rounded / 60);
  const remainingSeconds = rounded % 60;
  return minutes > 0 ? `${minutes} мин ${remainingSeconds} с` : `${remainingSeconds} с`;
}

export function taskPercent(task: DownloadTask, percent?: number | null): number {
  if (task.status === 'Completed') return 100;
  if (percent !== null && percent !== undefined && Number.isFinite(percent)) {
    return Math.max(0, Math.min(100, percent));
  }
  if (task.totalBytes <= 0) return 0;
  return Math.max(0, Math.min(100, (task.downloadedBytes / task.totalBytes) * 100));
}

const statusLabels: Record<DownloadStatus, string> = {
  Queued: 'В очереди',
  Downloading: 'Скачивание',
  PostProcessing: 'Обработка',
  Paused: 'Пауза',
  Completed: 'Готово',
  Failed: 'Ошибка',
};

function canPause(status: DownloadStatus): boolean {
  return status === 'Queued' || status === 'Downloading' || status === 'PostProcessing';
}

export function DownloadItem({ task }: DownloadItemProps) {
  const progress = useDownloadStore((state) => state.progressById[task.id]);
  const pauseDownload = useDownloadStore((state) => state.pauseDownload);
  const resumeDownload = useDownloadStore((state) => state.resumeDownload);
  const cancelDownload = useDownloadStore((state) => state.cancelDownload);
  const [busy, setBusy] = useState(false);
  const [confirmOpen, setConfirmOpen] = useState(false);
  const [deleteFiles, setDeleteFiles] = useState(false);
  const [actionError, setActionError] = useState<string | null>(null);
  const percent = taskPercent(task, progress?.percent);
  const actionable = task.status !== 'Completed' && task.status !== 'Failed';
  const terminal = task.status === 'Completed' || task.status === 'Failed';

  async function run(action: () => Promise<void>) {
    setBusy(true);
    try {
      await action();
      setActionError(null);
    } catch (error) {
      setActionError(error instanceof Error ? error.message : 'Не удалось выполнить действие.');
    } finally {
      setBusy(false);
    }
  }

  async function confirmCancel() {
    await run(() => cancelDownload(task.id, deleteFiles));
    setConfirmOpen(false);
  }

  return (
    <article className="download-item" data-testid={`download-item-${task.id}`}>
      <div className="download-item__thumbnail" aria-hidden="true">
        {task.thumbnailUrl ? <img src={task.thumbnailUrl} alt="" /> : <span>▶</span>}
      </div>
      <div className="download-item__body">
        <div className="download-item__heading">
          <h2 title={task.title}>{task.title}</h2>
          <span className={`download-item__status download-item__status--${task.status.toLowerCase()}`}>
            {statusLabels[task.status]}
          </span>
        </div>
        <div className="download-item__progress" role="progressbar" aria-label={`Прогресс загрузки ${task.title}`} aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(percent)}>
          <span style={{ width: `${percent}%` }} />
        </div>
        <div className="download-item__meta">
          <span>{formatBytes(task.downloadedBytes)}{task.totalBytes > 0 ? ` / ${formatBytes(task.totalBytes)}` : ''}</span>
          {progress?.speed ? <span>{formatBytes(progress.speed)}/с</span> : null}
          {task.status === 'Downloading' ? <span>Осталось: {formatEta(progress?.eta ?? null)}</span> : null}
          {task.errorMessage ? <span className="download-item__error" role="alert">{task.errorMessage}</span> : null}
          {actionError ? <span className="download-item__error" role="alert">{actionError}</span> : null}
        </div>
      </div>
      <div className="download-item__actions">
        {canPause(task.status) ? (
            <button type="button" data-testid={`pause-download-${task.id}`} disabled={busy} onClick={() => void run(() => pauseDownload(task.id))}>
            Пауза
          </button>
        ) : task.status === 'Paused' ? (
            <button type="button" data-testid={`resume-download-${task.id}`} disabled={busy} onClick={() => void run(() => resumeDownload(task.id))}>
            Продолжить
          </button>
        ) : null}
        {actionable ? (
          <button type="button" data-testid={`cancel-download-${task.id}`} disabled={busy} onClick={() => { setDeleteFiles(false); setConfirmOpen(true); }}>
            Отмена
          </button>
        ) : terminal ? (
          <button type="button" data-testid={`delete-download-${task.id}`} disabled={busy} onClick={() => { setDeleteFiles(false); setConfirmOpen(true); }}>
            Удалить
          </button>
        ) : null}
      </div>
      {confirmOpen ? (
        <ConfirmDialog
          title={task.status === 'Completed'
            ? 'Удалить загрузку?'
            : task.status === 'Failed'
              ? 'Удалить задачу?'
              : 'Отменить загрузку?'}
          description={terminal
            ? task.filePath
              ? 'Задача будет удалена из списка. Файл останется, если не выбрать удаление.'
              : 'Задача будет удалена из списка.'
            : 'Загрузка будет остановлена и удалена из очереди.'}
          confirmLabel={terminal ? 'Удалить задачу' : 'Отменить загрузку'}
          onClose={() => setConfirmOpen(false)}
          onConfirm={() => void confirmCancel()}
        >
          <label className="confirm-dialog__delete-files">
            <input type="checkbox" data-testid="delete-download-files" checked={deleteFiles} onChange={(event) => setDeleteFiles(event.target.checked)} />
            Удалить также загруженный файл
          </label>
        </ConfirmDialog>
      ) : null}
    </article>
  );
}
