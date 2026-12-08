import { describe, expect, it } from 'vitest';

import { formatBytes, formatEta, taskPercent } from './DownloadItem';
import type { DownloadTask } from '../types/ipc';

const task = { downloadedBytes: 500, totalBytes: 1000 } as DownloadTask;

describe('DownloadItem view helpers', () => {
  it('formats byte values and ETA for the queue metadata', () => {
    expect(formatBytes(0)).toBe('0 Б');
    expect(formatBytes(1024 * 2.5)).toBe('2.5 КБ');
    expect(formatEta(125)).toBe('2 мин 5 с');
    expect(formatEta(null)).toBe('—');
  });

  it('prefers parser progress and clamps invalid values', () => {
    expect(taskPercent(task, 75)).toBe(75);
    expect(taskPercent(task, 120)).toBe(100);
    expect(taskPercent(task, -1)).toBe(0);
    expect(taskPercent(task)).toBe(50);
  });

  it('shows a completed task as 100% even when the file size was unknown', () => {
    expect(taskPercent({ status: 'Completed', totalBytes: 0 } as DownloadTask)).toBe(100);
  });
});
