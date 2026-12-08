const outputDirectory = '/tmp/stream-grabber-e2e-downloads';

async function addDownload(url) {
  const existing = new Set(await $$('[data-testid^="download-item-"]').map((item) => item.getAttribute('data-testid')));
  await $('[data-testid="open-add-download"]').click();
  await $('[data-testid="video-url-input"]').setValue(url);
  await $('[data-testid="fetch-metadata"]').click();
  await $('[data-testid="metadata-success"]').waitForDisplayed({ timeout: 15000 });
  await $('[data-testid="output-dir-input"]').setValue(outputDirectory);
  await $('[data-testid="submit-download"]').click();
  let newItem;
  await browser.waitUntil(async () => {
    const items = await $$('[data-testid^="download-item-"]');
    for (const item of items) {
      if (!existing.has(await item.getAttribute('data-testid'))) {
        newItem = item;
        return true;
      }
    }
    return false;
  }, { timeout: 10000, timeoutMsg: 'The newly enqueued task did not appear in the queue.' });
  return newItem;
}

describe('Stream Grabber desktop acceptance', () => {
  it('fetches metadata and enqueues a download', async () => {
    await $('[data-testid="empty-queue"]').waitForDisplayed({ timeout: 30000 });
    const item = await addDownload('https://example.test/fake-video');
    await item.waitForDisplayed({ timeout: 10000 });
    if (!(await item.getText()).includes('Fake video')) {
      throw new Error('The queued task does not show the metadata title.');
    }
  });

  it('completes a successful fake download and renders the completed state', async () => {
    const item = await addDownload('https://example.test/fake-video');
    await browser.waitUntil(async () => (await item.getText()).includes('Готово'), {
      timeout: 15000,
      timeoutMsg: 'The fake yt-dlp download did not reach Completed.',
    });
  });

  it('pauses and then confirms cancellation of a running download', async () => {
    const item = await addDownload('https://example.test/slow');
    await item.waitForDisplayed({ timeout: 10000 });
    const itemTestId = await item.getAttribute('data-testid');
    const taskId = itemTestId.replace('download-item-', '');
    await $(`[data-testid="pause-download-${taskId}"]`).click();
    await browser.waitUntil(async () => (await item.getText()).includes('Пауза'), { timeout: 10000 });
    await $(`[data-testid="cancel-download-${taskId}"]`).click();
    await $('[role="dialog"]').waitForDisplayed();
    await $('[data-testid="confirm-destructive-action"]').click();
    await browser.waitUntil(async () => !(await $(`[data-testid="${itemTestId}"]`).isExisting()), {
      timeout: 10000,
      timeoutMsg: 'The canceled task remained in the queue.',
    });
  });
});
