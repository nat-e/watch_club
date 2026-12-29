import {stat} from 'node:fs/promises';
import {expect} from 'e2e';
import {TV_SHOW} from '../catalog.ts';
import {test} from '../fixtures.ts';

test('A User picks which file of an Episode to download', async ({
  signedIn: _,
  browser,
  closePopup,
  openContent,
  screen,
}) => {
  await test.step('Download on an Episode with two files lists both', async () => {
    await openContent(TV_SHOW);
    await screen.getByRole('button', 'Episodes').tap();
    await screen.getByRole('button', 'Download episode 2').tap();

    await expect(screen.getByRole('link', /^720p/)).toBeVisible();
    await expect(screen.getByRole('link', /^SD/)).toBeVisible();
  });

  // The mobile app leaves downloads to the phone's browser
  if (browser === undefined) {
    return;
  }

  await test.step('Pressing a file saves it, and leaves the others to press', async () => {
    const saved = await browser.waitForDownload(async () => {
      await screen.getByRole('link', /^720p/).tap();
    });

    expect(saved.suggestedFilename).toBe('S01E03 - SysOps and Users.720p.mkv');
    expect((await stat(saved.absolutePath)).size).toBeGreaterThan(0);
    await expect(screen.getByRole('link', /^SD/)).toBeVisible();
    await closePopup();
    await expect(screen.getByRole('link', /^SD/)).not.toBeVisible();
  });

  await test.step('Download on an Episode with one file saves it at once', async () => {
    const saved = await browser.waitForDownload(async () => {
      await screen.getByRole('button', 'Download episode 8').tap();
    });

    expect(saved.suggestedFilename).toBe('S01E09 - Compression.mkv');
  });
});
