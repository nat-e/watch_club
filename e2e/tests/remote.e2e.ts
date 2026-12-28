import {expect} from 'e2e';
import {stopInEpisode} from '../api.ts';
import type {ScreenPlay} from '../fake-screen.ts';
import {test} from '../fixtures.ts';

/** The TMDB ID of BBS: The Documentary, whose Episodes 5 and 6 the dev catalog has */
const TV_SHOW_TMDB_ID = '84836';

/** The Episode that plays on another Screen as each test starts. Its video lasts 4 minutes */
const ON_IPHONE: ScreenPlay = {
  kind: 'phone',
  screenName: 'iPhone 17',
  tvShowTmdbId: TV_SHOW_TMDB_ID,
  episodeNumber: 5,
  positionSeconds: 120,
};

test('The Remote controls the Screen that plays on another device, and stops it', async ({
  signedIn: _,
  openSection,
  platform,
  playOnScreen,
  screen,
  screenTitle,
}) => {
  const bar = screen.getByRole(
    platform === 'web' ? 'link' : 'button',
    /BBS: The Documentary.*iPhone 17/,
  );
  await openSection('Browse');

  // The app is already open: nothing reloads it
  const iPhone = await playOnScreen(ON_IPHONE);
  await bar.tap();
  await expect(screen.getByText('Artscene').first()).toBeVisible();

  // The buttons follow what the Screen says it does
  await screen.getByRole('button', 'Pause').tap();
  await expect(screen.getByRole('button', 'Play')).toBeVisible();
  const upNext = screen.getByRole('button', /^HPAC/);
  await upNext.tap();
  await expect(upNext).not.toBeVisible();

  await screen.getByRole('button', 'Stop on iPhone 17').tap();
  await expect(screenTitle('Home')).toBeVisible();
  await expect(bar).not.toBeVisible();
  await expect.poll(iPhone.hasStopped).toBe(true);
});

test('Play plays on the Screen that already plays, and opens the Remote', async ({
  signedIn: _,
  button,
  openContent,
  playOnScreen,
  playVersion,
  screen,
}) => {
  await playOnScreen(ON_IPHONE);
  await openContent({title: 'BBS: The Documentary', contentType: 'TV show', year: 2005});

  const play = button(/^(Play|Resume) S01E\d+$/);
  await play.tap();
  await playVersion();
  await expect(screen.getByRole('button', 'Stop on iPhone 17')).toBeVisible();

  // A tap misses the button while the sheet still slides in on an iPhone
  await expect(async () => {
    await screen.getByLabel('Close the Remote').first().tap();
    await expect(play).toBeVisible();
  }).toPass();
});

test('Watch here goes on with what another Screen plays', async ({
  signedIn: _,
  openSection,
  platform,
  playOnScreen,
  screen,
}) => {
  const bar = screen.getByRole(
    platform === 'web' ? 'link' : 'button',
    /BBS: The Documentary.*Firefox on Linux/,
  );
  const episode = await stopInEpisode(TV_SHOW_TMDB_ID, /* episodeNumber= */ 5, /* seconds= */ 10);
  await openSection('Browse');

  const firefox = await playOnScreen({
    ...ON_IPHONE,
    kind: 'browser',
    screenName: 'Firefox on Linux',
  });
  await bar.tap();
  // Its video would go on meanwhile
  await screen.getByRole('button', 'Pause').tap();
  await expect(screen.getByRole('button', 'Play')).toBeVisible();

  await screen.getByRole('button', 'Watch here').tap();
  await expect.poll(firefox.hasStopped).toBe(true);
  // Half the video, plus the 10 seconds that a Player reports its position after
  await expect.poll(episode.watchedPercent, {timeout: 60_000}).toBeGreaterThan(50);
  expect(await episode.watchedPercent()).toBeLessThan(65);
});

test('The Screen bar leaves with the tabs while You is open', async ({
  signedIn: _,
  app,
  button,
  openSection,
  platform,
  playOnScreen,
  screen,
}) => {
  if (platform === 'web') {
    test.skip('The web app has no tabs');
    return;
  }
  const screenBar = screen.getByRole('button', /BBS: The Documentary.*iPhone 17/);
  await openSection('Browse');
  await playOnScreen(ON_IPHONE);
  // As long as a tap waits: an emulator is slow to show it just after signing in
  await expect(screenBar).toBeVisible({timeout: 30_000});

  await screen.getByRole('button', 'You').tap();
  await expect(button('Sign out')).toBeVisible();
  await expect(screenBar).not.toBeVisible();

  await app.back();
  await expect(screenBar).toBeVisible();
});
