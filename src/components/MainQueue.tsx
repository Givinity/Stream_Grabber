import { useEffect } from 'react';
import { useState } from 'react';

import { AddDownloadModal } from './AddDownloadModal';
import { DownloadItem } from './DownloadItem';
import { SettingsModal } from './SettingsModal';
import { useDownloadStore } from '../store/useDownloadStore';
import { getErrorMessage } from '../utils/errors';

export interface MainQueueProps {
  onAddDownload?: () => void;
}

export function EmptyQueue({ onAddDownload }: MainQueueProps) {
  return (
    <section className="empty-queue" data-testid="empty-queue">
      <div className="empty-queue__icon" aria-hidden="true">↓</div>
      <h2>Очередь пуста</h2>
      <p>Добавьте ссылку на видео, чтобы начать загрузку.</p>
      <button type="button" onClick={onAddDownload}>Добавить загрузку</button>
    </section>
  );
}

function BinaryStatusBanner() {
  const status = useDownloadStore((state) => state.binariesStatus);
  const checkBinaries = useDownloadStore((state) => state.checkBinaries);
  const settings = useDownloadStore((state) => state.settings ?? { outputDir: '', proxy: '', cookiesPath: '', maxConcurrent: 3 });
  const loadSettings = useDownloadStore((state) => state.loadSettings);
  const updateYtDlp = useDownloadStore((state) => state.updateYtDlp);
  const [updating, setUpdating] = useState(false);
  const [checking, setChecking] = useState(status === null);
  const [updateError, setUpdateError] = useState<string | null>(null);
  const [checkError, setCheckError] = useState<string | null>(null);

  useEffect(() => {
    if (status) {
      setChecking(false);
      return;
    }
    let active = true;
    setChecking(true);
    void checkBinaries().then(() => {
      if (active) setCheckError(null);
    }).catch((error) => {
      if (active) setCheckError(getErrorMessage(error));
    }).finally(() => {
      if (active) setChecking(false);
    });
    return () => { active = false; };
  }, [status, checkBinaries]);

  if (!status) {
    return (
      <aside className="binary-status binary-status--checking" data-testid="binary-status" aria-busy={checking}>
        <div>
          <strong>{checking ? 'Проверяем бинарники…' : 'Не удалось проверить бинарники'}</strong>
          {checking ? <p role="status">Проверяем yt-dlp и ffmpeg перед загрузкой.</p> : null}
          {checkError ? <p role="alert">{checkError}</p> : null}
        </div>
        {!checking ? <button type="button" data-testid="retry-binary-check" onClick={() => {
          setCheckError(null);
          setChecking(true);
          void checkBinaries().catch((error) => setCheckError(getErrorMessage(error))).finally(() => setChecking(false));
        }}>Повторить</button> : null}
      </aside>
    );
  }
  const ready = status.ytDlpReady && status.ffmpegReady;
  const update = async () => {
    setUpdating(true);
    setUpdateError(null);
    try {
      await updateYtDlp();
      await checkBinaries();
    } catch (error) {
      setUpdateError(getErrorMessage(error));
    } finally {
      setUpdating(false);
    }
  };

  return (
    <aside className={`binary-status ${ready ? 'binary-status--ready' : 'binary-status--missing'}`} data-testid="binary-status">
      <div>
      <strong>{ready ? 'Бинарники готовы' : 'Требуется настройка бинарников'}</strong>
        <p>{status.message}</p>
        {updateError ? <p role="alert">{updateError}</p> : null}
      </div>
      {!status.ytDlpReady ? <button type="button" data-testid="update-yt-dlp" disabled={updating} onClick={() => void update()}>{updating ? 'Установка…' : 'Установить yt-dlp'}</button> : null}
    </aside>
  );
}

export function MainQueue({ onAddDownload }: MainQueueProps) {
  const [modalOpen, setModalOpen] = useState(false);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const tasks = useDownloadStore((state) => state.tasks);
  const loading = useDownloadStore((state) => state.loading);
  const error = useDownloadStore((state) => state.error);
  const loadDownloads = useDownloadStore((state) => state.loadDownloads);
  const startEventListeners = useDownloadStore((state) => state.startEventListeners);
  const checkBinaries = useDownloadStore((state) => state.checkBinaries);
  const settings = useDownloadStore((state) => state.settings ?? { outputDir: '', proxy: '', cookiesPath: '', maxConcurrent: 3 });
  const loadSettings = useDownloadStore((state) => state.loadSettings);
  const openAddDownload = () => {
    onAddDownload?.();
    setModalOpen(true);
  };

  useEffect(() => {
    let cleanup: (() => void) | undefined;
    void Promise.all([loadDownloads(), startEventListeners(), loadSettings?.()]).then(([, unlisten]) => {
      cleanup = unlisten;
    });
    return () => cleanup?.();
  }, [loadDownloads, startEventListeners, checkBinaries, loadSettings]);

  if (loading && tasks.length === 0) {
    return <main className="main-queue" data-testid="queue-loading" aria-busy="true">Загрузка очереди…</main>;
  }

  if (error && tasks.length === 0) {
    return (
      <main className="main-queue" data-testid="queue-error">
        <p role="alert">Не удалось загрузить очередь: {error}</p>
        <button type="button" onClick={() => void loadDownloads()}>Повторить</button>
      </main>
    );
  }

  return (
    <main className="main-queue" data-testid="main-queue">
      <header className="main-queue__header">
        <div>
          <p className="main-queue__eyebrow">Stream Grabber</p>
          <h1>Загрузки</h1>
        </div>
          <div className="main-queue__header-actions">
            <button type="button" data-testid="open-settings" onClick={() => setSettingsOpen(true)}>Настройки</button>
            <button type="button" data-testid="open-add-download" onClick={openAddDownload}>+ Добавить</button>
          </div>
      </header>
      <BinaryStatusBanner />
      {tasks.length === 0 ? (
        <EmptyQueue onAddDownload={openAddDownload} />
      ) : (
        <section className="download-list" aria-label="Список загрузок">
          {tasks.map((task) => <DownloadItem key={task.id} task={task} />)}
        </section>
      )}
      {modalOpen ? <AddDownloadModal initialOutputDir={settings.outputDir} onClose={() => setModalOpen(false)} /> : null}
      {settingsOpen ? <SettingsModal initialSettings={settings} onClose={() => setSettingsOpen(false)} /> : null}
    </main>
  );
}
