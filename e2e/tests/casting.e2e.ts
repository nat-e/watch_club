import {expect} from 'e2e';
import {stopInEpisode} from '../api.ts';
import {test} from '../fixtures.ts';

/** The TMDB ID of BBS: The Documentary, whose Episodes 5 and 6 the dev catalog has */
const TV_SHOW_TMDB_ID = '84836';

test('The Remote controls the TV that the User casts to', async ({
  signedIn: _,
  browser,
  button,
  openContent,
  openSection,
  playVersion,
  screen,
  screenTitle,
}) => {
  if (browser === undefined) {
    test.skip('The mobile app only casts to a real Chromecast');
    return;
  }

  // Its video lasts 4 minutes
  const episode = await stopInEpisode(TV_SHOW_TMDB_ID, /* episodeNumber= */ 5, /* seconds= */ 60);
  await openContent({title: 'BBS: The Documentary', contentType: 'TV show', year: 2005});
  // The web app only casts from Chrome, which the tests' browser doesn't say it is
  await browser.addInitScript('window.chrome ??= {};');
  await browser.reload();
  await button('Resume S01E05').tap();
  await playVersion();
  // The TV goes on as the Player is, which is paused until its video loads
  const isPlaying = () => browser.evaluate(() => document.querySelector('video')?.paused === false);
  await expect.poll(isPlaying, {timeout: 30_000}).toBe(true);

  // The emulator opens the TV in a window, which plays WatchClub's receiver page
  await screen.getByRole('button', 'Play on a TV').tap();
  await expect(screen.getByRole('heading', 'Artscene')).toBeVisible({timeout: 30_000});
  // The TV saves where it is, from where the Player was
  await expect.poll(episode.watchedPercent, {timeout: 60_000}).toBeGreaterThan(27);

  await screen.getByRole('button', 'Pause').tap();
  await expect(screen.getByText('Paused on')).toBeVisible();
  await screen.getByRole('button', /^HPAC/).tap();
  await expect(screen.getByRole('heading', /^HPAC/)).toBeVisible();

  await openSection('Browse');
  await expect(screenTitle('Browse')).toBeVisible();
  await screen.getByRole('link', /Open the Remote/).tap();
  await screen.getByRole('button', /^Stop casting/).tap();
  await expect(screenTitle('Home')).toBeVisible();
  await expect(screen.getByRole('link', /Open the Remote/)).not.toBeVisible();
});
