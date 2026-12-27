import {expect} from 'e2e';
import {stopInEpisode} from '../api.ts';
import {type TvCast, test} from '../fixtures.ts';

/** The TMDB ID of BBS: The Documentary, whose Episodes 5 and 6 the dev catalog has */
const TV_SHOW_TMDB_ID = '84836';

/** The Episode that plays on the TV as each test starts */
const CAST: TvCast = {tvName: 'Living Room', tvShowTmdbId: TV_SHOW_TMDB_ID, episodeNumber: 5};

test('The Remote controls the TV that the User cast to from another device', async ({
  signedIn: _,
  castToTv,
  openSection,
  platform,
  screen,
  screenTitle,
}) => {
  const tvBar = screen.getByRole(
    platform === 'web' ? 'link' : 'button',
    /BBS: The Documentary.*Living Room/,
  );
  await openSection('Browse');

  // The app is already open: nothing reloads it
  await castToTv(CAST);
  await tvBar.tap();
  await expect(screen.getByText('Artscene').first()).toBeVisible();

  // The buttons follow what the TV says it does
  await screen.getByRole('button', 'Pause').tap();
  await expect(screen.getByRole('button', 'Play')).toBeVisible();
  const upNext = screen.getByRole('button', /^HPAC/);
  await upNext.tap();
  await expect(upNext).not.toBeVisible();

  await screen.getByRole('button', /^Stop casting/).tap();
  await expect(screenTitle('Home')).toBeVisible();
  await expect(tvBar).not.toBeVisible();
});

test('Play plays on the TV that the User is on, and opens the Remote', async ({
  signedIn: _,
  button,
  castToTv,
  openContent,
  playVersion,
  screen,
}) => {
  await castToTv(CAST);
  await openContent({title: 'BBS: The Documentary', contentType: 'TV show', year: 2005});

  const play = button(/S01E\d+ on TV$/);
  await play.tap();
  await playVersion();
  await expect(screen.getByRole('button', /^Stop casting/)).toBeVisible();

  // A tap misses the button while the sheet still slides in on an iPhone
  await expect(async () => {
    await screen.getByLabel('Close the Remote').first().tap();
    await expect(play).toBeVisible();
  }).toPass();
});

test('The Remote controls the browser that the User watches in, then goes on here', async ({
  signedIn: _,
  openSection,
  platform,
  playInBrowser,
  screen,
}) => {
  const bar = screen.getByRole(
    platform === 'web' ? 'link' : 'button',
    /BBS: The Documentary.*Firefox on Linux/,
  );
  // Its video lasts 4 minutes
  const episode = await stopInEpisode(TV_SHOW_TMDB_ID, /* episodeNumber= */ 5, /* seconds= */ 10);
  await openSection('Browse');

  // The app is already open: nothing reloads it
  const player = await playInBrowser({
    browserName: 'Firefox on Linux',
    tvShowTmdbId: TV_SHOW_TMDB_ID,
    episodeNumber: 5,
    positionSeconds: 120,
  });
  await bar.tap();
  await expect(screen.getByText('Artscene').first()).toBeVisible();
  await screen.getByRole('button', 'Pause').tap();
  await expect(screen.getByRole('button', 'Play')).toBeVisible();

  await screen.getByRole('button', 'Watch here').tap();
  await expect.poll(player.hasStopped).toBe(true);
  // Half the video, plus the 10 seconds that a Player reports its position after
  await expect.poll(episode.watchedPercent, {timeout: 60_000}).toBeGreaterThan(50);
  expect(await episode.watchedPercent()).toBeLessThan(65);
});

test('The TV bar leaves with the tabs while You is open', async ({
  signedIn: _,
  app,
  button,
  castToTv,
  openSection,
  platform,
  screen,
}) => {
  if (platform === 'web') {
    test.skip('The web app has no tabs');
    return;
  }
  const tvBar = screen.getByRole('button', /BBS: The Documentary.*Living Room/);
  await openSection('Browse');
  await castToTv(CAST);
  await expect(tvBar).toBeVisible();

  await screen.getByRole('button', 'You').tap();
  await expect(button('Sign out')).toBeVisible();
  await expect(tvBar).not.toBeVisible();

  await app.back();
  await expect(tvBar).toBeVisible();
});
