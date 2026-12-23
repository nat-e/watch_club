import {expect} from 'e2e';
import {playElsewhere, stopInEpisode} from '../api.ts';
import {test} from '../fixtures.ts';

/** The TMDB ID of BBS: The Documentary, whose Episodes the dev catalog has */
const TV_SHOW_TMDB_ID = '84836';

test('The Player stops once the User plays on another device', async ({
  signedIn: _,
  button,
  openContent,
  platform,
  screen,
  screenTitle,
}) => {
  const link = (label: string) =>
    platform === 'web' ? screen.getByRole('link', label) : button(label);
  // Its video lasts 4 minutes
  const episode = await stopInEpisode(TV_SHOW_TMDB_ID, /* episodeNumber= */ 5, /* seconds= */ 60);
  await openContent({title: 'BBS: The Documentary', contentType: 'TV show', year: 2005});
  await link('Resume S01E05').tap();
  // Playing, as it saves the position
  await expect.poll(episode.watchedPercent, {timeout: 60_000}).toBeGreaterThan(27);

  await playElsewhere(TV_SHOW_TMDB_ID, /* episodeNumber= */ 5);

  await expect(screen.getByText('Playing somewhere else')).toBeVisible();
  await link('Back home').tap();
  await expect(screenTitle('Home')).toBeVisible();
});
