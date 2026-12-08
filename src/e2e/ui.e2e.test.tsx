// @vitest-environment jsdom

import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { AddDownloadModal } from '../components/AddDownloadModal';
import { MainQueue } from '../components/MainQueue';
import { SettingsModal } from '../components/SettingsModal';
import { DownloadItem } from '../components/DownloadItem';

const mockIpc = vi.hoisted(() => ({
  fetchMetadata: vi.fn(),
  enqueueDownload: vi.fn(),
  loadDownloads: vi.fn(),
  startEventListeners: vi.fn(),
  checkBinaries: vi.fn(),
  updateYtDlp: vi.fn(),
  pauseDownload: vi.fn(),
  resumeDownload: vi.fn(),
  cancelDownload: vi.fn(),
}));

vi.mock('../store/useDownloadStore', () => ({
  useDownloadStore: (selector: (state: typeof mockIpc & { tasks: never[]; loading: boolean; error: null; binariesStatus: null; settings: { outputDir: string; proxy: string; cookiesPath: string; maxConcurrent: number }; loadSettings: () => Promise<void>; saveSettings: () => Promise<void>; progressById: Record<string, never> }) => unknown) =>
    selector({ ...mockIpc, tasks: [], loading: false, error: null, binariesStatus: null, settings: { outputDir: '', proxy: '', cookiesPath: '', maxConcurrent: 3 }, loadSettings: async () => undefined, saveSettings: async () => undefined, progressById: {} }),
}));

const metadata = {
  id: 'fake-video',
  title: 'Fake video',
  uploader: 'Fake channel',
  durationSeconds: 12,
  thumbnailUrl: null,
  webpageUrl: 'https://example.test/fake-video',
  formats: [{
    formatId: '18', ext: 'mp4', resolution: '720p', filesize: 1024, vcodec: 'avc', acodec: 'aac',
  }],
};

describe('UI E2E flows with mocked Tauri IPC', () => {
  beforeEach(() => {
    mockIpc.fetchMetadata.mockResolvedValue(metadata);
    mockIpc.enqueueDownload.mockResolvedValue('task-e2e-1');
    mockIpc.loadDownloads.mockResolvedValue(undefined);
    mockIpc.startEventListeners.mockResolvedValue(() => undefined);
    mockIpc.checkBinaries.mockResolvedValue({ ytDlpReady: true, ffmpegReady: true, message: 'Готово' });
  });

  afterEach(() => {
    cleanup();
    vi.clearAllMocks();
  });

  it('adds a download from URL through metadata preview to the queue', async () => {
    const user = userEvent.setup();
    const onClose = vi.fn();
    render(<AddDownloadModal onClose={onClose} />);

    await user.type(screen.getByTestId('video-url-input'), metadata.webpageUrl);
    await user.click(screen.getByTestId('fetch-metadata'));
    expect((await screen.findByTestId('metadata-success')).textContent).toContain('Fake video');

    await user.type(screen.getByTestId('output-dir-input'), '/videos');
    await user.click(screen.getByTestId('submit-download'));

    await waitFor(() => expect(mockIpc.enqueueDownload).toHaveBeenCalledWith({
      url: metadata.webpageUrl,
      title: metadata.title,
      thumbnailUrl: null,
      formatSpec: '18',
      sectionRange: null,
      outputDir: '/videos',
    }));
    expect(onClose).toHaveBeenCalledOnce();
  });

  it('opens settings from the queue and persists normalized values', async () => {
    const user = userEvent.setup();
    const storage = new Map<string, string>();
    vi.stubGlobal('localStorage', {
      getItem: (key: string) => storage.get(key) ?? null,
      setItem: (key: string, value: string) => storage.set(key, value),
    });

    render(<MainQueue />);
    await user.click(screen.getByTestId('open-settings'));
    expect(screen.getByRole('dialog').textContent).toContain('Настройки');
    await user.type(screen.getByTestId('settings-output-dir'), ' /videos ');
    await user.type(screen.getByTestId('settings-proxy'), ' http://proxy ');
    const concurrency = screen.getByTestId('settings-max-concurrent');
    fireEvent.change(concurrency, { target: { value: '4' } });
    await user.click(screen.getByTestId('save-settings'));

    expect(screen.queryByRole('dialog')).toBeNull();
    expect(JSON.parse(storage.get('yt-tweak.settings.v1') ?? '{}')).toMatchObject({
      outputDir: '/videos',
      proxy: 'http://proxy',
      maxConcurrent: 4,
    });
  });

  it('opens the add-download flow from the empty queue', async () => {
    const user = userEvent.setup();
    render(<MainQueue />);
    expect(screen.getByTestId('empty-queue')).not.toBeNull();

    await user.click(screen.getByTestId('open-add-download'));
    expect(screen.getByRole('dialog').textContent).toContain('Добавить загрузку');
    expect(screen.getByTestId('video-url-input')).not.toBeNull();
  });

  it('announces metadata loading and renders a safe metadata error', async () => {
    const user = userEvent.setup();
    let rejectMetadata!: (reason: Error) => void;
    mockIpc.fetchMetadata.mockReturnValueOnce(new Promise((_, reject) => { rejectMetadata = reject; }));
    render(<AddDownloadModal onClose={vi.fn()} />);

    await user.type(screen.getByTestId('video-url-input'), metadata.webpageUrl);
    await user.click(screen.getByTestId('fetch-metadata'));
    expect(screen.getByTestId('metadata-loading').textContent).toContain('Получаем информацию');
    rejectMetadata(new Error('Проверьте ссылку: недоступно'));
    expect((await screen.findByTestId('metadata-error')).getAttribute('role')).toBe('alert');
  });

  it('confirms cancellation and only deletes files when explicitly selected', async () => {
    const user = userEvent.setup();
    const task = {
      id: 'cancel-e2e', url: metadata.webpageUrl, title: metadata.title, thumbnailUrl: null,
      formatSpec: '18', sectionRange: null, outputDir: '/videos', filePath: null,
      status: 'Downloading' as const, downloadedBytes: 1, totalBytes: 10, errorMessage: null,
      createdAt: 1, updatedAt: 1,
    };
    render(<DownloadItem task={task} />);
    await user.click(screen.getByTestId('cancel-download-cancel-e2e'));
    expect(screen.getByRole('dialog').textContent).toContain('Отменить загрузку?');
    await user.click(screen.getByTestId('delete-download-files'));
    await user.click(screen.getByTestId('confirm-destructive-action'));
    await waitFor(() => expect(mockIpc.cancelDownload).toHaveBeenCalledWith('cancel-e2e', true));
  });

  it('requires confirmation before removing a completed task and its file', async () => {
    const user = userEvent.setup();
    const task = {
      id: 'completed-e2e', url: metadata.webpageUrl, title: metadata.title, thumbnailUrl: null,
      formatSpec: '18', sectionRange: null, outputDir: '/videos', filePath: '/videos/fake.mp4',
      status: 'Completed' as const, downloadedBytes: 10, totalBytes: 10, errorMessage: null,
      createdAt: 1, updatedAt: 1,
    };
    render(<DownloadItem task={task} />);
    await user.click(screen.getByTestId('delete-download-completed-e2e'));
    expect(screen.getByRole('dialog').textContent).toContain('Удалить загрузку?');
    await user.click(screen.getByTestId('delete-download-files'));
    await user.click(screen.getByTestId('confirm-destructive-action'));
    await waitFor(() => expect(mockIpc.cancelDownload).toHaveBeenCalledWith('completed-e2e', true));
  });

  it('allows removing a failed task from the queue', async () => {
    const user = userEvent.setup();
    const task = {
      id: 'failed-e2e', url: metadata.webpageUrl, title: metadata.title, thumbnailUrl: null,
      formatSpec: '18', sectionRange: null, outputDir: '/videos', filePath: null,
      status: 'Failed' as const, downloadedBytes: 0, totalBytes: 0, errorMessage: 'Ошибка загрузки',
      createdAt: 1, updatedAt: 1,
    };
    render(<DownloadItem task={task} />);

    await user.click(screen.getByTestId('delete-download-failed-e2e'));
    expect(screen.getByRole('dialog').textContent).toContain('Удалить задачу?');
    await user.click(screen.getByTestId('confirm-destructive-action'));
    await waitFor(() => expect(mockIpc.cancelDownload).toHaveBeenCalledWith('failed-e2e', false));
  });

  it('renders every download lifecycle state with a readable label', () => {
    const task = {
      id: 'state-e2e', url: metadata.webpageUrl, title: metadata.title, thumbnailUrl: null,
      formatSpec: '18', sectionRange: null, outputDir: '/videos', filePath: null,
      downloadedBytes: 0, totalBytes: 100, errorMessage: null, createdAt: 1, updatedAt: 1,
    };
    const states = [
      ['Queued', 'В очереди'],
      ['Downloading', 'Скачивание'],
      ['Paused', 'Пауза'],
      ['PostProcessing', 'Обработка'],
      ['Completed', 'Готово'],
      ['Failed', 'Ошибка'],
    ] as const;

    for (const [status, label] of states) {
      const view = render(<DownloadItem task={{ ...task, status }} />);
      expect(screen.getByText(label)).not.toBeNull();
      view.unmount();
    }
  });

  it('traps keyboard focus in modal and closes with Escape', async () => {
    const user = userEvent.setup();
    render(<MainQueue />);
    const openSettings = screen.getByTestId('open-settings');
    await user.click(openSettings);
    const dialog = screen.getByRole('dialog');
    const closeButton = screen.getByRole('button', { name: 'Закрыть' });
    expect(dialog.contains(document.activeElement)).toBe(true);

    closeButton.focus();
    await user.tab();
    expect(dialog.contains(document.activeElement)).toBe(true);
    await user.keyboard('{Escape}');
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(document.activeElement).toBe(openSettings);
  });
});
