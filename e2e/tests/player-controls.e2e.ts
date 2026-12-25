import {expect} from 'e2e';
import {stopInEpisode} from '../api.ts';
import {test} from '../fixtures.ts';

/** The TMDB ID of BBS: The Documentary, whose Episodes the dev catalog has */
const TV_SHOW_TMDB_ID = '84836';

test("The phone's Player goes on from where the User drags the seek bar", async ({
  signedIn: _,
  button,
  openContent,
  platform,
  playVersion,
  screen,
}) => {
  if (platform === 'web') {
    test.skip("The web Player's seek bar is Video.js's");
    return;
  }

  // Halfway through its 4 minutes, so in the middle of the seek bar
  const episode = await stopInEpisode(TV_SHOW_TMDB_ID, /* episodeNumber= */ 5, /* seconds= */ 120);
  await openContent({title: 'BBS: The Documentary', contentType: 'TV show', year: 2005});
  await button('Resume S01E05').tap();
  await playVersion();

  // The controls stay while the video is paused
  await screen.getByRole('button', 'Pause').tap();
  const play = screen.getByRole('button', /^Play$/);
  await play.waitFor();
  // iOS gives the role of a slider no name to React Native's adjustable views
  const seekBar =
    platform === 'ios' ? screen.getByLabel('Seek') : screen.getByRole('slider', /^Seek/);
  // From the bar's middle to under this button, on its right
  await seekBar.first().dragTo(screen.getByRole('button', 'Forward 10 seconds'));
  await play.tap();

  // Too soon for a video that only played on from 50%
  await expect.poll(episode.watchedPercent, {timeout: 25_000}).toBeGreaterThan(65);
});
