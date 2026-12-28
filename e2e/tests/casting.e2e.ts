import {expect} from 'e2e';
import {stopInEpisode} from '../api.ts';
import {TV_SHOW, tvShowEpisode} from '../catalog.ts';
import {test} from '../fixtures.ts';

// The mobile app only casts to a real Chromecast
test('The Remote controls the TV that the User casts to', {platforms: ['web']}, async ({
  signedIn: _,
  browser,
  button,
  openContent,
  openSection,
  playVersion,
  screen,
  screenTitle,
  user,
}) => {
  const episode = await test.step('The Player plays the Episode', async () => {
    // Its video lasts 4 minutes
    const startedEpisode = await stopInEpisode(user, tvShowEpisode(5), /* seconds= */ 60);
    await openContent(TV_SHOW);
    // The web app only casts from Chrome, which the tests' browser doesn't say it is
    await browser.addInitScript('window.chrome ??= {};');
    await browser.reload();
    await button('Resume S01E05').tap();
    await playVersion();
    // The TV goes on as the Player is, which is paused until its video loads
    const isPlaying = () =>
      browser.evaluate(() => document.querySelector('video')?.paused === false);
    await expect.poll(isPlaying, {timeout: 30_000}).toBe(true);
    return startedEpisode;
  });

  await test.step('Play on a TV goes on with the Episode on the TV', async () => {
    // The emulator opens the TV in a window, which plays WatchClub's receiver page
    await screen.getByRole('button', 'Play on a TV').tap();
    await expect(screen.getByRole('heading', 'Artscene')).toBeVisible({timeout: 30_000});
    // The TV saves where it is, from where the Player was
    await expect.poll(episode.watchedPercent, {timeout: 60_000}).toBeGreaterThan(27);
  });

  await test.step('The Remote pauses the TV, and plays what comes next', async () => {
    await screen.getByRole('button', 'Pause').tap();
    await expect(screen.getByText('Paused on')).toBeVisible();
    await screen.getByRole('button', /^HPAC/).tap();
    await expect(screen.getByRole('heading', /^HPAC/)).toBeVisible();
  });

  await test.step('Stop stops the TV, and leaves the Remote', async () => {
    await openSection('Browse');
    await expect(screenTitle('Browse')).toBeVisible();
    await screen.getByRole('link', /Open the Remote/).tap();
    await screen.getByRole('button', /^Stop on/).tap();
    await expect(screenTitle('Home')).toBeVisible();
    await expect(screen.getByRole('link', /Open the Remote/)).not.toBeVisible();
  });
});
