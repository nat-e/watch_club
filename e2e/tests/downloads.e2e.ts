import {stat} from 'node:fs/promises';
import {expect} from 'e2e';
import {type SearchedContent, test} from '../fixtures.ts';

/**
 * A TV Show of the dev catalog, whose Episode 2 has two files, in SD and in 720p, and whose Episode 8
 * has one
 */
const TV_SHOW: SearchedContent = {
  title: 'BBS: The Documentary',
  contentType: 'TV show',
  year: 2005,
};

test('Download on an Episode with two files lists both', async ({
  signedIn: _,
  openContent,
  screen,
}) => {
  await openContent(TV_SHOW);

  await screen.getByRole('button', 'Episodes').tap();
  await screen.getByRole('button', 'Download episode 2').tap();

  await expect(screen.getByRole('link', /^720p/)).toBeVisible();
  await expect(screen.getByRole('link', /^SD/)).toBeVisible();
});

test('Download saves the file pressed, and leaves the others to press', async ({
  signedIn: _,
  browser,
  openContent,
  screen,
}) => {
  if (browser === undefined) {
    test.skip("The mobile app leaves downloads to the phone's browser");
    return;
  }
  await openContent(TV_SHOW);
  await screen.getByRole('button', 'Episodes').tap();
  await screen.getByRole('button', 'Download episode 2').tap();

  const download = await browser.waitForDownload(async () => {
    await screen.getByRole('link', /^720p/).tap();
  });

  expect(download.suggestedFilename).toBe('S01E03 - SysOps and Users.720p.mkv');
  expect((await stat(download.absolutePath)).size).toBeGreaterThan(0);
  await expect(screen.getByRole('link', /^SD/)).toBeVisible();
});

test('Download saves the only file of an Episode or a Movie without asking', async ({
  signedIn: _,
  browser,
  openContent,
  screen,
}) => {
  if (browser === undefined) {
    test.skip("The mobile app leaves downloads to the phone's browser");
    return;
  }
  await openContent(TV_SHOW);
  // Each Episode has its own
  await screen.getByRole('button', 'Episodes').waitFor();
  await expect(screen.getByRole('button', 'Download')).not.toBeVisible();
  await screen.getByRole('button', 'Episodes').tap();
  const episode = await browser.waitForDownload(async () => {
    await screen.getByRole('button', 'Download episode 8').tap();
  });
  expect(episode.suggestedFilename).toMatch(/\.mkv$/);
  await screen.getByRole('button', 'Close').tap();

  await openContent({title: 'A Trip to Mars', contentType: 'Movie', year: 1918});
  const movie = await browser.waitForDownload(async () => {
    await screen.getByRole('button', 'Download').tap();
  });
  expect(movie.suggestedFilename).toMatch(/^A Trip to Mars.*\.mkv$/);
});

test('Download on a Book asks which file, by its format', async ({
  signedIn: _,
  browser,
  openSection,
  platform,
  revealPosterAction,
  screen,
}) => {
  await openSection('Browse');
  await screen.getByRole('radio', 'Books').tap();

  // The dev catalog has an EPUB and an AZW3 of it
  const book = screen
    .getByRole(platform === 'web' ? 'link' : 'button', 'Pride and Prejudice')
    .first();
  const downloadButton = screen.getByRole('button', 'Download Pride and Prejudice').first();
  await revealPosterAction(book, downloadButton);
  await downloadButton.tap();
  await expect(screen.getByRole('link', /^EPUB/)).toBeVisible();
  await expect(screen.getByRole('link', /^AZW3/)).toBeVisible();

  // The mobile app leaves downloads to the phone's browser
  if (browser !== undefined) {
    const download = await browser.waitForDownload(async () => {
      await screen.getByRole('link', /^EPUB/).tap();
    });
    expect(download.suggestedFilename).toMatch(/Pride and Prejudice\.epub$/);
    expect((await stat(download.absolutePath)).size).toBeGreaterThan(0);
  }
});
