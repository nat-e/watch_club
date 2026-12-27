import {expect} from 'e2e';
import {finishEpisode, stopInEpisode, suggestedFile} from '../api.ts';
import {type SearchedContent, test} from '../fixtures.ts';

/**
 * The TMDB ID of BBS: The Documentary. The dev catalog has its Episodes 2 and 3–4, which are one file,
 * in SD and in 720p, and its Episode 8 in SD alone
 */
const TV_SHOW_TMDB_ID = '84836';
const TV_SHOW: SearchedContent = {
  title: 'BBS: The Documentary',
  contentType: 'TV show',
  year: 2005,
};

/** The file of Episode 2 in 720p */
const HD_FILE = 'S01E03 - SysOps and Users.720p.mkv';

/** Has the User watch Episode 1 in SD: Episode 2 comes next, and Play suggests it in SD. */
async function finishFirstEpisode(): Promise<void> {
  await finishEpisode(TV_SHOW_TMDB_ID, /* episodeNumber= */ 1, 'S01E01-E02 - Baud.mkv');
}

/** Returns the file of Episode 2 that the User last played, once they played one. */
async function lastPlayedOfSecondEpisode(): Promise<string> {
  return await suggestedFile(TV_SHOW_TMDB_ID, /* episodeNumber= */ 2);
}

test("Play asks which version from a TV Show's page, and plays the one selected", async ({
  signedIn: _,
  button,
  openContent,
  playVersion,
  version,
}) => {
  await finishFirstEpisode();
  await openContent(TV_SHOW);

  await button('Play S01E02').tap();
  await expect(version('SD', {checked: true})).toBeVisible();
  await playVersion('720p');

  // Once the Player saves its position
  await expect.poll(lastPlayedOfSecondEpisode, {timeout: 60_000}).toBe(HD_FILE);
});

test('Play asks which version from the Episodes', async ({
  signedIn: _,
  openContent,
  platform,
  playVersion,
  screen,
}) => {
  await finishFirstEpisode();
  await openContent(TV_SHOW);

  await screen.getByRole('button', 'Episodes').tap();
  await screen.getByRole('button', platform === 'web' ? 'Play episode 2' : /S01E02/).tap();
  await playVersion('720p');

  await expect.poll(lastPlayedOfSecondEpisode, {timeout: 60_000}).toBe(HD_FILE);
});

test('Play asks which version from Home', async ({signedIn: _, button, playVersion}) => {
  await finishFirstEpisode();

  await button('Play S01E02').tap();
  await playVersion('720p');

  await expect.poll(lastPlayedOfSecondEpisode, {timeout: 60_000}).toBe(HD_FILE);
});

test('Selecting a version, then closing the pop-up, plays nothing', async ({
  signedIn: _,
  button,
  openContent,
  screen,
  version,
}) => {
  await finishFirstEpisode();
  await openContent(TV_SHOW);

  await button('Play S01E02').tap();
  await version('720p').tap();
  await version('720p', {checked: true}).waitFor();
  // Android shows it as an unnamed button, beside its label
  await screen.getByRole('button', 'Close').or(screen.getByLabel('Close')).first().tap();

  // Playing would make it Resume, and suggest what played
  await button('Play S01E02').tap();
  await expect(version('SD', {checked: true})).toBeVisible();
});

test('Play plays an Episode with one version without asking', async ({
  signedIn: _,
  button,
  openContent,
}) => {
  // Its video lasts 4 minutes
  const episode = await stopInEpisode(TV_SHOW_TMDB_ID, /* episodeNumber= */ 8, /* seconds= */ 60);
  await openContent(TV_SHOW);

  await button('Resume S01E08').tap();

  await expect.poll(episode.watchedPercent, {timeout: 60_000}).toBeGreaterThan(27);
});

test('Next and a reload stay in the version picked without asking', async ({
  signedIn: _,
  browser,
  button,
  openContent,
  playVersion,
  screen,
}) => {
  if (browser === undefined) {
    test.skip("The mobile app's Player has no address to reload");
    return;
  }
  await finishFirstEpisode();
  await openContent(TV_SHOW);
  await button('Play S01E02').tap();
  await playVersion('720p');

  await screen.getByRole('button', 'Play S01E03–E04').tap();
  // Once the Player saves its position
  const lastPlayed = () => suggestedFile(TV_SHOW_TMDB_ID, /* episodeNumber= */ 3);
  await expect
    .poll(lastPlayed, {timeout: 60_000})
    .toBe('S01E04-E05 - Make It Pay + FidoNet.720p.mkv');
  const address = await browser.url();
  await browser.reload();

  await expect(screen.getByRole('button', 'Play S01E05')).toBeVisible();
  await expect(screen.getByText('S01E03–E04')).toBeVisible();
  expect(await browser.url()).toBe(address);
});

test('Play plays the version picked on the TV, and opens the Remote', async ({
  signedIn: _,
  openContent,
  platform,
  playOnScreen,
  playVersion,
  screen,
}) => {
  await finishFirstEpisode();
  await playOnScreen({
    kind: 'tv',
    screenName: 'Living Room',
    tvShowTmdbId: TV_SHOW_TMDB_ID,
    episodeNumber: 5,
    positionSeconds: 0,
  });
  await openContent(TV_SHOW);

  await screen.getByRole('button', 'Episodes').tap();
  await screen.getByRole('button', platform === 'web' ? 'Play episode 2' : /S01E02/).tap();
  await playVersion('720p');

  const stop = screen.getByRole('button', 'Stop on Living Room');
  await expect(stop).toBeVisible();
  await expect(screen.getByText('SysOps and Users').first()).toBeVisible();
  await expect.poll(lastPlayedOfSecondEpisode).toBe(HD_FILE);

  // On mobile, back to the Episodes it was picked from. On web, the Remote is a page
  if (platform !== 'web') {
    // A tap misses the button while the sheet still slides in on an iPhone
    await expect(async () => {
      await screen.getByLabel('Close the Remote').first().tap();
      await expect(stop).not.toBeVisible();
    }).toPass();
    await expect(screen.getByRole('button', /S01E02 · SysOps and Users/)).toBeVisible();
  }
});
