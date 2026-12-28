import {randomUUID} from 'node:crypto';
import {expect} from 'e2e';
import {createUser, finishEpisodeAs} from '../api.ts';
import type {ScreenPlay} from '../fake-screen.ts';
import {test} from '../fixtures.ts';

/** The TMDB ID of BBS: The Documentary, whose Episodes the dev catalog has */
const TV_SHOW_TMDB_ID = '84836';

test('Home shows what another User watches, then that they finished it', async ({
  signedIn: _,
  platform,
  playOnScreen,
  screen,
  screenTitle,
}) => {
  const username = `lea_${randomUUID().slice(0, 8)}`;
  const contentRole = platform === 'web' ? 'link' : 'button';

  // Home is already open: nothing reloads it
  const token = await createUser(username);
  const play: ScreenPlay = {
    kind: 'phone',
    screenName: 'iPhone',
    tvShowTmdbId: TV_SHOW_TMDB_ID,
    episodeNumber: 5,
    positionSeconds: 60,
  };
  await playOnScreen(play, token);
  const watchingNow = screen.getByRole(
    contentRole,
    new RegExp(`BBS: The Documentary\\W*${username} · S01E05`),
  );
  await screen.scrollUntilVisible(watchingNow);

  // They leave Watching Now as another Screen plays the end
  await finishEpisodeAs(token, TV_SHOW_TMDB_ID, /* episodeNumber= */ 5);
  await expect(watchingNow).not.toBeVisible();
  const activity = screen.getByText(`${username} watched BBS: The Documentary S01E05`);
  await screen.scrollUntilVisible(activity);

  // The Activity Feed comes last on Home, after what the Instance Administrator continues
  const watchedShow = screen.getByRole(contentRole, /^BBS: The Documentary$/).last();
  await screen.scrollUntilVisible(watchedShow);
  await watchedShow.tap();
  await expect(screenTitle('BBS: The Documentary')).toBeVisible();
});

test('Home shows the User what they watch on a TV, as they start and stop', async ({
  signedIn: _,
  platform,
  playOnScreen,
  screen,
}) => {
  // Home is already open: nothing reloads it
  const tv = await playOnScreen({
    kind: 'tv',
    screenName: 'Living Room',
    tvShowTmdbId: TV_SHOW_TMDB_ID,
    episodeNumber: 5,
    positionSeconds: 60,
  });
  const role = platform === 'web' ? 'link' : 'button';
  const yourself = screen.getByRole(role, /BBS: The Documentary\W*You · S01E05/);
  const bar = screen.getByRole(role, /BBS: The Documentary.*Living Room/);
  // An Emulator that just started is slow to show changes. Scrolling before the bar shows would go past
  // the row
  await expect(bar).toBeVisible({timeout: 30_000});
  await screen.scrollUntilVisible(yourself);

  tv.disconnect();
  await expect(yourself).not.toBeVisible({timeout: 30_000});
});

test('Home shows what is new in the Library, and opens it', async ({
  signedIn: _,
  platform,
  screen,
  screenTitle,
}) => {
  // iOS reads headings as plain texts
  const rowHeading =
    platform === 'ios'
      ? screen.getByText('New on WatchClub')
      : screen.getByRole('heading', 'New on WatchClub');
  // The last Movie that the seed's import of the dev catalog adds
  const newestMovie = screen.getByRole(platform === 'web' ? 'link' : 'button', /^White Zombie\b/);

  // Scrolling while Home loads would go past the row as it shows
  await rowHeading.waitFor();
  await screen.scrollUntilVisible(newestMovie);
  // In its corner, as Play is in its middle
  const corner = {position: {x: 16, y: 16}};
  if (platform !== 'web') {
    // On a touch screen, the first tap shows Play, and the next one opens the Movie
    const play = screen.getByRole('button', 'Play White Zombie');
    await expect(play).not.toBeVisible();
    await newestMovie.tap(corner);
    await expect(play).toBeVisible();
  }
  await newestMovie.tap(corner);

  await expect(screenTitle('White Zombie')).toBeVisible();
});
