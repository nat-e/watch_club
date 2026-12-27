import {expect} from 'e2e';
import {ADMIN, playOnNewScreen, signIn, stopInEpisode} from '../api.ts';
import {test} from '../fixtures.ts';

/** The TMDB ID of BBS: The Documentary, whose Episodes the dev catalog has */
const TV_SHOW_TMDB_ID = '84836';

test('The Player stops once the User plays on another device', async ({
  signedIn: _,
  button,
  openContent,
  platform,
  playVersion,
  screen,
  screenTitle,
}) => {
  // Its video lasts 4 minutes
  const episode = await stopInEpisode(TV_SHOW_TMDB_ID, /* episodeNumber= */ 5, /* seconds= */ 60);
  await openContent({title: 'BBS: The Documentary', contentType: 'TV show', year: 2005});
  await button('Resume S01E05').tap();
  await playVersion();
  // Playing, as it saves the position
  await expect.poll(episode.watchedPercent, {timeout: 60_000}).toBeGreaterThan(27);

  await playOnNewScreen(
    TV_SHOW_TMDB_ID,
    /* episodeNumber= */ 5,
    {kind: 'phone', name: 'Pixel 9'},
    await signIn(ADMIN),
  );

  await expect(screen.getByText('Playing somewhere else')).toBeVisible();
  const backHome = platform === 'web' ? screen.getByRole('link', 'Back home') : button('Back home');
  await backHome.tap();
  await expect(screenTitle('Home')).toBeVisible();
});
