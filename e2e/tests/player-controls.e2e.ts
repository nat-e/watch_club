import {expect} from 'e2e';
import {ADMIN, playOnNewScreen, signIn, stopInEpisode} from '../api.ts';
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

test('The Player skips the Intro of an Episode', async ({signedIn: _, button, openContent}) => {
  // A second into its Intro, which its chapters say lasts from 44 to 61 seconds of 240
  const episode = await stopInEpisode(TV_SHOW_TMDB_ID, /* episodeNumber= */ 8, /* seconds= */ 45);
  await openContent({title: 'BBS: The Documentary', contentType: 'TV show', year: 2005});
  await button('Resume S01E08').tap();

  const skipIntro = button('Skip intro');
  await skipIntro.tap();

  await expect(skipIntro).not.toBeVisible();
  // Too soon for a video that only played on: it would take 15 seconds
  await expect.poll(episode.watchedPercent, {timeout: 10_000}).toBeGreaterThanOrEqual(25);
});

test('A click outside a menu only closes it', async ({
  signedIn: _,
  button,
  openContent,
  platform,
  playVersion,
  screen,
}) => {
  if (platform !== 'web') {
    test.skip("The phone's menus are the system's, and sheets");
    return;
  }

  // In the middle of what the menu covers, which a tap on the element itself would refuse
  const position = {x: 10, y: 10};
  await screen.getByRole('button', /^admin/).tap();
  await screen.getByRole('menuitem', 'Settings').waitFor();
  await screen.getByText('Browse').first().tap({position});
  await expect(screen.getByRole('menuitem', 'Settings')).not.toBeVisible();
  await expect(screen.getByRole('heading', 'Home')).toBeVisible();

  await stopInEpisode(TV_SHOW_TMDB_ID, /* episodeNumber= */ 5, /* seconds= */ 60);
  await openContent({title: 'BBS: The Documentary', contentType: 'TV show', year: 2005});
  await button('Resume S01E05').tap();
  await playVersion();
  await screen.getByRole('button', 'Audio').tap();
  const menuItem = screen.getByRole('menuitemradio').first();
  await menuItem.waitFor();
  await screen
    .getByText('BBS: The Documentary')
    .first()
    .tap({position: {x: 10, y: 200}});
  await expect(menuItem).not.toBeVisible();
  await expect(screen.getByRole('button', 'Pause')).toBeVisible();
});

/** The time the Player takes at most to load S01E05 and play to its Credits, from 175 seconds */
const REACH_CREDITS_TIMEOUT = 75_000;

test('The Player counts down to the next Episode, then plays it', {timeout: 180_000}, async ({
  signedIn: _,
  button,
  openContent,
  playVersion,
  screen,
}) => {
  // The Credits that its season shares can only start after 180 seconds of its 240
  const episode = await stopInEpisode(TV_SHOW_TMDB_ID, /* episodeNumber= */ 5, /* seconds= */ 175);
  await openContent({title: 'BBS: The Documentary', contentType: 'TV show', year: 2005});
  await button('Resume S01E05').tap();
  await playVersion();

  await expect(button('Cancel')).toBeVisible({timeout: REACH_CREDITS_TIMEOUT});

  await expect(screen.getByRole('button', 'Play S01E05')).toBeVisible({timeout: 30_000});
  await expect.poll(episode.watchedPercent).toBeNull();
});

test('The Player stays on the Episode once the User cancels', {timeout: 240_000}, async ({
  signedIn: _,
  button,
  openContent,
  playVersion,
  screen,
}) => {
  await stopInEpisode(TV_SHOW_TMDB_ID, /* episodeNumber= */ 5, /* seconds= */ 175);
  await openContent({title: 'BBS: The Documentary', contentType: 'TV show', year: 2005});
  await button('Resume S01E05').tap();
  await playVersion();

  const cancel = button('Cancel');
  await expect(cancel).toBeVisible({timeout: REACH_CREDITS_TIMEOUT});
  await cancel.tap();
  await expect(cancel).not.toBeVisible();

  // Once the video ends: until then, this button says Pause
  await expect(screen.getByRole('button', /^(Play|Replay)$/)).toBeVisible({timeout: 90_000});
  // The phone's controls hid before the end, and have to stay after a jump back too
  await screen.getByRole('button', /^(Back|Seek backward) 10 seconds$/).tap();
  await screen.getByRole('button', 'Play S01E06').tap();
  await expect(screen.getByRole('button', 'Play S01E05')).toBeVisible({timeout: 30_000});
});

test('The Player stays in fullscreen from one Episode to the next, until another device plays', async ({
  signedIn: _,
  browser,
  button,
  openContent,
  playVersion,
  screen,
}) => {
  if (browser === undefined) {
    test.skip("The phone's Player always fills the screen");
    return;
  }

  await stopInEpisode(TV_SHOW_TMDB_ID, /* episodeNumber= */ 5, /* seconds= */ 60);
  await openContent({title: 'BBS: The Documentary', contentType: 'TV show', year: 2005});
  await button('Resume S01E05').tap();
  await playVersion();
  await screen.getByRole('button', 'Enter fullscreen').tap();
  await expect(screen.getByRole('button', 'Exit fullscreen')).toBeVisible();

  await screen.getByRole('button', 'Play S01E06').tap();

  await expect(screen.getByRole('button', 'Play S01E05')).toBeVisible({timeout: 30_000});
  await expect(screen.getByRole('button', 'Exit fullscreen')).toBeVisible();

  await playOnNewScreen(
    TV_SHOW_TMDB_ID,
    /* episodeNumber= */ 5,
    {kind: 'phone', name: 'Pixel 9'},
    await signIn(ADMIN),
  );
  await expect(screen.getByText('Playing somewhere else')).toBeVisible();
  const isInFullscreen = () => browser.evaluate<boolean>('document.fullscreenElement !== null');
  await expect.poll(isInFullscreen).toBe(false);
});
