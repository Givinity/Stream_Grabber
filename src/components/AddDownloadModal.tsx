import { useEffect, useState, type FormEvent } from 'react';

import { useDownloadStore } from '../store/useDownloadStore';
import { getErrorMessage } from '../utils/errors';
import type { DownloadRequest, FormatInfo, VideoMeta } from '../types/ipc';
import { ModalDialog } from './ModalDialog';

export interface AddDownloadModalProps {
  onClose: () => void;
  onCreated?: (taskId: string) => void;
  initialOutputDir?: string;
}

export function formatDuration(seconds: number | null): string {
  if (seconds === null || !Number.isFinite(seconds) || seconds < 0) return 'Продолжительность неизвестна';
  const total = Math.round(seconds);
  const hours = Math.floor(total / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  const remaining = total % 60;
  return hours > 0
    ? `${hours}:${String(minutes).padStart(2, '0')}:${String(remaining).padStart(2, '0')}`
    : `${minutes}:${String(remaining).padStart(2, '0')}`;
}

export function formatLabel(format: FormatInfo): string {
  const details = [format.ext, format.resolution, format.filesize ? `${Math.round(format.filesize / 1024 / 1024)} МБ` : null]
    .filter(Boolean)
    .join(' · ');
  return `${format.formatId}${details ? ` — ${details}` : ''}`;
}

export function buildDownloadRequest(
  meta: VideoMeta,
  formatSpec: string,
  sectionRange: string,
  outputDir: string,
): DownloadRequest {
  return {
    url: meta.webpageUrl,
    title: meta.title,
    thumbnailUrl: meta.thumbnailUrl,
    formatSpec,
    sectionRange: sectionRange.trim() || null,
    outputDir: outputDir.trim(),
  };
}

export function AddDownloadModal({ onClose, onCreated, initialOutputDir = '' }: AddDownloadModalProps) {
  const fetchMetadata = useDownloadStore((state) => state.fetchMetadata);
  const enqueueDownload = useDownloadStore((state) => state.enqueueDownload);
  const [url, setUrl] = useState('');
  const [meta, setMeta] = useState<VideoMeta | null>(null);
  const [formatSpec, setFormatSpec] = useState('bv*+ba/b');
  const [sectionRange, setSectionRange] = useState('');
  const [outputDir, setOutputDir] = useState(initialOutputDir);
  const [loadingMeta, setLoadingMeta] = useState(false);
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    setMeta(null);
    setError(null);
  }, [url]);

  async function handleFetchMetadata() {
    if (!url.trim()) {
      setError('Введите ссылку на видео.');
      return;
    }
    setLoadingMeta(true);
    setError(null);
    try {
      const result = await fetchMetadata(url.trim());
      setMeta(result);
      setFormatSpec(result.formats[0]?.formatId ?? 'bv*+ba/b');
    } catch (reason) {
      setError(getErrorMessage(reason));
    } finally {
      setLoadingMeta(false);
    }
  }

  async function handleSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!meta) {
      await handleFetchMetadata();
      return;
    }
    if (!outputDir.trim()) {
      setError('Укажите папку сохранения.');
      return;
    }
    setSubmitting(true);
    setError(null);
    try {
      const taskId = await enqueueDownload(buildDownloadRequest(meta, formatSpec, sectionRange, outputDir));
      onCreated?.(taskId);
      onClose();
    } catch (reason) {
      setError(getErrorMessage(reason));
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <ModalDialog className="add-download-modal" labelledBy="add-download-title" onClose={onClose}>
        <header className="add-download-modal__header">
          <div>
            <p className="main-queue__eyebrow">Новая задача</p>
            <h2 id="add-download-title">Добавить загрузку</h2>
          </div>
          <button type="button" aria-label="Закрыть" onClick={onClose}>×</button>
        </header>
        <form onSubmit={(event) => void handleSubmit(event)}>
          <label>
            Ссылка на видео
            <div className="add-download-modal__url-row">
              <input
                data-testid="video-url-input"
                value={url}
                onChange={(event) => setUrl(event.target.value)}
                placeholder="https://youtube.com/watch?v=…"
                type="url"
                autoFocus
                required
              />
              <button type="button" data-testid="fetch-metadata" disabled={loadingMeta || !url.trim()} onClick={() => void handleFetchMetadata()}>
                {loadingMeta ? 'Проверка…' : 'Проверить'}
              </button>
            </div>
          </label>

          {loadingMeta ? <p data-testid="metadata-loading" role="status" aria-live="polite">Получаем информацию о видео…</p> : null}
          {meta ? (
            <div className="add-download-modal__preview" data-testid="metadata-success" role="status">
              {meta.thumbnailUrl ? <img src={meta.thumbnailUrl} alt="" /> : null}
              <div>
                <strong>{meta.title}</strong>
                <span>{formatDuration(meta.durationSeconds)}{meta.uploader ? ` · ${meta.uploader}` : ''}</span>
              </div>
            </div>
          ) : null}

          <label>
            Формат
            <select value={formatSpec} onChange={(event) => setFormatSpec(event.target.value)} disabled={!meta}>
              <option value="bv*+ba/b">Лучшее доступное качество</option>
              {meta?.formats.map((format) => (
                <option key={format.formatId} value={format.formatId}>{formatLabel(format)}</option>
              ))}
            </select>
          </label>
          <label>
            Фрагмент по времени <span className="field-hint">необязательно</span>
            <input data-testid="section-range-input" value={sectionRange} onChange={(event) => setSectionRange(event.target.value)} placeholder="*00:01:00-00:05:00" />
          </label>
          <label>
            Папка сохранения
            <input data-testid="output-dir-input" value={outputDir} onChange={(event) => setOutputDir(event.target.value)} placeholder="/home/user/Videos" required />
          </label>

          {error ? <p className="form-error" data-testid="metadata-error" role="alert">{error}</p> : null}
          <footer className="add-download-modal__footer">
            <button type="button" onClick={onClose}>Отмена</button>
            <button type="submit" data-testid="submit-download" disabled={loadingMeta || submitting}>
              {submitting ? 'Добавление…' : meta ? 'Добавить в очередь' : 'Получить информацию'}
            </button>
          </footer>
        </form>
    </ModalDialog>
  );
}
