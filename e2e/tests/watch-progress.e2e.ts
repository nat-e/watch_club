import {randomUUID} from 'node:crypto';
import {expect} from 'e2e';
import {markMovieNotWatched, stopInEpisode, watchMovieAsNewUser, watchOnlyEpisode} from '../api.ts';
import {test} from '../fixtures.ts';

/** The TMDB ID of BBS: The Documentary, whose Episode 7 the dev catalog lacks */
const TV_SHOW_TMDB_ID = '84836';

/** The TMDB ID of Big Buck Bunny */
const BIG_BUCK_BUNNY_TMDB_ID = '10378';

test('Play waits for a missing Episode, until the TV Show is marked as watched', async ({
  signedIn: _,
  button,
  openContent,
  platform,
  screen,
}) => {
  await watchOnlyEpisode(TV_SHOW_TMDB_ID, 6);

  await openContent({title: 'BBS: The Documentary', contentType: 'TV show', year: 2005});

  await expect(button('Play S01E07')).toBeVisible();
  await expect(screen.getByText("S01E07 isn't available yet.").first()).toBeVisible();

  await screen.getByRole('button', 'Mark as watched').tap();
  await expect(screen.getByRole('button', 'Watched')).toBeVisible();
  // After the last Episode, Play starts over
  await expect(button('Play S01E01')).toBeVisible();

  // Every Episode is, then the TV Show isn't once one of them isn't
  await screen.getByRole('button', 'Episodes').tap();
  const firstEpisodeCheck = screen.getByRole(
    platform === 'web' ? 'button' : 'checkbox',
    'Watched episode 1',
  );
  await firstEpisodeCheck.tap();
  await expect(screen.getByRole('button', 'Mark as watched').first()).toBeVisible();
});

test('Resume plays an Episode from where the User stopped, and saves how far they get', async ({
  signedIn: _,
  button,
  openContent,
  playVersion,
}) => {
  // Its video lasts 4 minutes
  const episode = await stopInEpisode(TV_SHOW_TMDB_ID, /* episodeNumber= */ 5, /* seconds= */ 60);

  await openContent({title: 'BBS: The Documentary', contentType: 'TV show', year: 2005});
  await button('Resume S01E05').tap();
  await playVersion();

  // They stopped at 25%. It would save about 4% if it played from the beginning
  await expect.poll(episode.watchedPercent, {timeout: 60_000}).toBeGreaterThan(27);
});

test('Next starts an Episode over, and a reload then resumes it', async ({
  signedIn: _,
  browser,
  openContent,
  platform,
  playVersion,
  screen,
}) => {
  // Halfway through its video
  const nextEpisode = await stopInEpisode(
    TV_SHOW_TMDB_ID,
    /* episodeNumber= */ 6,
    /* seconds= */ 120,
  );
  await openContent({title: 'BBS: The Documentary', contentType: 'TV show', year: 2005});
  await screen.getByRole('button', 'Episodes').tap();
  const firstEpisode = screen.getByRole('button', platform === 'web' ? 'Play episode 5' : /S01E05/);
  await screen.scrollUntilVisible(firstEpisode);
  await firstEpisode.tap();
  await playVersion();

  await screen.getByRole('button', 'Play S01E06').tap();
  // Once the Player saves its position, which would be past the half if it resumed
  await expect.poll(nextEpisode.watchedPercent, {timeout: 60_000}).toBeLessThan(25);

  // The mobile app's Player has no address to reload
  if (browser === undefined) {
    return;
  }
  await browser.evaluate(() => {
    const video = document.querySelector('video');
    if (video !== null) {
      video.currentTime = 120;
    }
    return null;
  });
  await expect.poll(nextEpisode.watchedPercent, {timeout: 60_000}).toBeGreaterThan(40);
  const percentBeforeReload = await nextEpisode.watchedPercent();
  await browser.reload();
  // The browser can refuse to play with sound on a page that the User hasn't touched yet, and leaves
  // the video paused. It decides once the video has loaded
  const readPlayState = () =>
    browser.evaluate(() => {
      const video = document.querySelector('video');
      if (video === null || video.readyState < HTMLMediaElement.HAVE_ENOUGH_DATA) {
        return 'loading';
      }
      return video.paused ? 'paused' : 'playing';
    });
  await expect.poll(readPlayState, {timeout: 30_000}).not.toBe('loading');
  if ((await readPlayState()) === 'paused') {
    await screen.getByRole('button', 'Play').tap();
  }
  // It would save about 4% if it started over
  await expect
    .poll(nextEpisode.watchedPercent, {timeout: 60_000})
    .toBeGreaterThan((percentBeforeReload ?? 0) + 4);
});

test('Previous starts over the Episode that the User just resumed', async ({
  signedIn: _,
  button,
  openContent,
  playVersion,
  screen,
}) => {
  // Halfway through its 4 minutes
  const episode = await stopInEpisode(TV_SHOW_TMDB_ID, /* episodeNumber= */ 5, /* seconds= */ 120);
  await openContent({title: 'BBS: The Documentary', contentType: 'TV show', year: 2005});
  await button('Resume S01E05').tap();
  await playVersion();

  await screen.getByRole('button', 'Play S01E06').tap();
  await screen.getByRole('button', 'Play S01E05').tap();

  // Once the Player saves its position, which would be past the half if it resumed
  await expect.poll(episode.watchedPercent, {timeout: 60_000}).toBeLessThan(25);
});

test('Home shows what to continue as another device plays it, until the User hides it', async ({
  signedIn: _,
  button,
  screen,
}) => {
  const resume = button('Resume S01E05');

  // The API stands for the other device, and Home is already open: nothing reloads it
  await stopInEpisode(TV_SHOW_TMDB_ID, /* episodeNumber= */ 5, /* seconds= */ 60);
  await expect(resume).toBeVisible();

  await screen.getByRole('button', 'Hide BBS: The Documentary').tap();
  await expect(resume).not.toBeVisible();

  await stopInEpisode(TV_SHOW_TMDB_ID, /* episodeNumber= */ 5, /* seconds= */ 70);
  await expect(resume).toBeVisible();
});

test('the page of a Movie lists who watched it, and the User once they mark it as watched', async ({
  signedIn: _,
  openContent,
  platform,
  screen,
}) => {
  // The targets of a run, and the retries, share the test database: each creates its own second User
  const username = `lea_${randomUUID().slice(0, 8)}`;
  await markMovieNotWatched(BIG_BUCK_BUNNY_TMDB_ID);
  await watchMovieAsNewUser(BIG_BUCK_BUNNY_TMDB_ID, username);
  // A tile says "lea_1a2b3c4d", "Watched" and "5 seconds ago", after its avatar's initial on web
  const whoWatchedIt = (name: string) => {
    const tile = new RegExp(`${name}\\W*Watched\\W*(now|\\d+ \\w+ ago)`);
    return platform === 'web'
      ? screen.getByRole('listitem').filter({hasText: tile})
      : screen.getByLabel(tile);
  };

  await openContent({title: 'Big Buck Bunny', contentType: 'Movie', year: 2008});
  await screen.scrollUntilVisible(whoWatchedIt(username));
  await expect(whoWatchedIt('You')).not.toBeVisible();

  const markAsWatched = screen.getByRole('button', 'Mark as watched');
  // Up to the top first: scrolling back to the button could stop with it under the navigation bar
  await screen.scrollTo('top');
  await screen.scrollUntilVisible(markAsWatched);
  await markAsWatched.tap();
  await screen.scrollUntilVisible(whoWatchedIt('You'));

  await expect(whoWatchedIt(username)).toBeVisible();
});
