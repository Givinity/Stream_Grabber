import { useState, type FormEvent } from 'react';
import { useDownloadStore } from '../store/useDownloadStore';
import { ModalDialog } from './ModalDialog';

export interface DownloadSettings {
  outputDir: string;
  proxy: string;
  cookiesPath: string;
  maxConcurrent: number;
}

export const DEFAULT_SETTINGS: DownloadSettings = {
  outputDir: '',
  proxy: '',
  cookiesPath: '',
  maxConcurrent: 3,
};

const SETTINGS_STORAGE_KEY = 'yt-tweak.settings.v1';


export function normalizeSettings(value: Partial<DownloadSettings>): DownloadSettings {
  const maxConcurrent = Number(value.maxConcurrent);
  return {
    outputDir: typeof value.outputDir === 'string' ? value.outputDir.trim() : DEFAULT_SETTINGS.outputDir,
    proxy: typeof value.proxy === 'string' ? value.proxy.trim() : DEFAULT_SETTINGS.proxy,
    cookiesPath: typeof value.cookiesPath === 'string' ? value.cookiesPath.trim() : DEFAULT_SETTINGS.cookiesPath,
    maxConcurrent: Number.isFinite(maxConcurrent) ? Math.max(1, Math.min(10, Math.round(maxConcurrent))) : DEFAULT_SETTINGS.maxConcurrent,
  };
}

export function loadSettings(storage: Pick<Storage, 'getItem'> = localStorage): DownloadSettings {
  try {
    const raw = storage.getItem(SETTINGS_STORAGE_KEY);
    return raw ? normalizeSettings(JSON.parse(raw) as Partial<DownloadSettings>) : DEFAULT_SETTINGS;
  } catch {
    return DEFAULT_SETTINGS;
  }
}

export function saveSettings(settings: DownloadSettings, storage: Pick<Storage, 'setItem'> = localStorage): void {
  try {
    storage.setItem(SETTINGS_STORAGE_KEY, JSON.stringify(normalizeSettings(settings)));
  } catch {
    // Settings are a convenience; a restricted webview must not block the UI.
  }
}

export interface SettingsModalProps {
  initialSettings?: DownloadSettings;
  onClose: () => void;
  onSave?: (settings: DownloadSettings) => void;
}

export function SettingsModal({ initialSettings = loadSettings(), onClose, onSave }: SettingsModalProps) {
  const [settings, setSettings] = useState<DownloadSettings>(() => normalizeSettings(initialSettings));
  const saveBackendSettings = useDownloadStore((state) => state.saveSettings);

  function update<K extends keyof DownloadSettings>(key: K, value: DownloadSettings[K]) {
    setSettings((current) => ({ ...current, [key]: value }));
  }

  function handleSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const next = normalizeSettings(settings);
    saveSettings(next);
    if (saveBackendSettings) {
      void saveBackendSettings(next).then((saved) => { onSave?.(saved); onClose(); }).catch(() => onClose());
    } else {
      onSave?.(next);
      onClose();
    }
  }

  return (
    <ModalDialog className="settings-modal" labelledBy="settings-title" onClose={onClose}>
        <header className="settings-modal__header">
          <div>
            <p className="main-queue__eyebrow">Конфигурация</p>
            <h2 id="settings-title">Настройки</h2>
          </div>
          <button type="button" aria-label="Закрыть" onClick={onClose}>×</button>
        </header>
        <form onSubmit={handleSubmit}>
          <label>
            Папка сохранения
              <input
                data-testid="settings-output-dir"
              value={settings.outputDir}
              onChange={(event) => update('outputDir', event.target.value)}
              placeholder="/home/user/Videos"
            />
            <span className="field-hint">Будет использоваться по умолчанию для новых загрузок.</span>
          </label>
          <label>
            Прокси <span className="field-hint">необязательно</span>
              <input
                data-testid="settings-proxy"
              value={settings.proxy}
              onChange={(event) => update('proxy', event.target.value)}
              placeholder="http://user:password@host:port"
              inputMode="url"
            />
          </label>
          <label>
            Файл cookies <span className="field-hint">необязательно</span>
              <input
                data-testid="settings-cookies"
              value={settings.cookiesPath}
              onChange={(event) => update('cookiesPath', event.target.value)}
              placeholder="/home/user/cookies.txt"
            />
          </label>
          <label>
            Параллельные загрузки
              <input
                data-testid="settings-max-concurrent"
              type="number"
              min={1}
              max={10}
              step={1}
              value={settings.maxConcurrent}
              onChange={(event) => update('maxConcurrent', Number(event.target.value))}
            />
            <span className="field-hint">От 1 до 10 задач одновременно.</span>
          </label>
          <footer className="settings-modal__footer">
            <button type="button" onClick={onClose}>Отмена</button>
            <button type="submit" data-testid="save-settings">Сохранить</button>
          </footer>
        </form>
    </ModalDialog>
  );
}
