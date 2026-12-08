import { describe, expect, it, vi } from 'vitest';

import { DEFAULT_SETTINGS, loadSettings, normalizeSettings, saveSettings } from './SettingsModal';

describe('SettingsModal settings persistence', () => {
  it('normalizes paths and clamps the concurrency limit', () => {
    expect(normalizeSettings({
      outputDir: ' /videos ',
      proxy: ' http://proxy ',
      cookiesPath: ' ',
      maxConcurrent: 99,
    })).toEqual({
      outputDir: '/videos',
      proxy: 'http://proxy',
      cookiesPath: '',
      maxConcurrent: 10,
    });
  });

  it('round-trips settings through a storage-like object and falls back on invalid JSON', () => {
    const values = new Map<string, string>();
    const storage = {
      getItem: (key: string) => values.get(key) ?? null,
      setItem: (key: string, value: string) => void values.set(key, value),
    };
    const settings = { ...DEFAULT_SETTINGS, outputDir: '/videos', maxConcurrent: 4 };

    saveSettings(settings, storage);
    expect(loadSettings(storage)).toEqual(settings);
    values.set('yt-tweak.settings.v1', '{broken');
    expect(loadSettings(storage)).toEqual(DEFAULT_SETTINGS);
  });

  it('does not throw when storage is unavailable', () => {
    const storage = {
      getItem: vi.fn(() => { throw new Error('blocked'); }),
      setItem: vi.fn(() => { throw new Error('blocked'); }),
    };
    expect(loadSettings(storage)).toEqual(DEFAULT_SETTINGS);
    expect(() => saveSettings(DEFAULT_SETTINGS, storage)).not.toThrow();
  });
});
