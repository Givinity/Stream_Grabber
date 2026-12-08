import { describe, expect, it } from 'vitest';

import { buildDownloadRequest, formatDuration, formatLabel } from './AddDownloadModal';
import type { FormatInfo, VideoMeta } from '../types/ipc';

const meta: VideoMeta = {
  id: 'abc',
  title: 'Test video',
  uploader: 'Channel',
  durationSeconds: 3661,
  thumbnailUrl: 'https://example.test/thumb.jpg',
  webpageUrl: 'https://example.test/video',
  formats: [],
};

describe('AddDownloadModal helpers', () => {
  it('formats video duration and format options', () => {
    const format: FormatInfo = {
      formatId: '18', ext: 'mp4', resolution: '360p', filesize: 2 * 1024 * 1024, vcodec: 'avc', acodec: 'aac',
    };
    expect(formatDuration(3661)).toBe('1:01:01');
    expect(formatDuration(null)).toBe('Продолжительность неизвестна');
    expect(formatLabel(format)).toBe('18 — mp4 · 360p · 2 МБ');
  });

  it('builds the backend request and normalizes optional section range', () => {
    expect(buildDownloadRequest(meta, '18', '  *00:01:00-00:02:00  ', ' /videos ')).toEqual({
      url: meta.webpageUrl,
      title: meta.title,
      thumbnailUrl: meta.thumbnailUrl,
      formatSpec: '18',
      sectionRange: '*00:01:00-00:02:00',
      outputDir: '/videos',
    });
  });
});
