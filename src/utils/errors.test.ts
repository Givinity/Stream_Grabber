import { describe, expect, it } from 'vitest';

import { getErrorMessage } from './errors';

describe('getErrorMessage', () => {
  it('uses the safe message from structured IPC errors', () => {
    expect(getErrorMessage({ code: 'NETWORK', category: 'network', message: 'Проверьте подключение.' }))
      .toBe('Проверьте подключение.');
  });

  it('does not render object errors as [object Object]', () => {
    expect(getErrorMessage({ code: 'INTERNAL' })).toBe('Произошла ошибка. Повторите попытку.');
  });
});
