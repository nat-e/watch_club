import type {Browser} from '@e2e-dev/web';
import {expect, type Locator, type Screen} from 'e2e';
import {finishEpisode, playOnNewScreen, stopInEpisode, suggestedFile} from '../api.ts';
import {TV_SHOW, tvShowEpisode} from '../catalog.ts';
import {test} from '../fixtures.ts';

/** The time between a tap on Play and the first position that the Player saves, at most */
const POSITION_SAVE_TIMEOUT = 60_000;

/** The file of Episodes 3 and 4 in 720p */
const THIRD_EPISODE_HD_FILE = 'S01E04-E05 - Make It Pay + FidoNet.720p.mkv';

test('A User watches Episodes one after the other', {timeout: 300_000}, async ({
  signedIn: _,
  browser,
  button,
  closePopup,
  openContent,
  platform,
  playVersion,
  screen,
  screenTitle,
  showPlayerControls,
  user,
  version,
}) => {
  // In the middle of Episode 3, then Episode 1 in SD: Episode 2 comes next, and Play suggests it in SD
  const thirdEpisode = await stopInEpisode(user, tvShowEpisode(3), /* seconds= */ 200);
  await finishEpisode(user, tvShowEpisode(1), 'S01E01-E02 - Baud.mkv');

  await test.step('Closing the pop-up of versions plays nothing', async () => {
    await openContent(TV_SHOW);
    await button('Play S01E02').tap();
    await version('720p').tap();
    await version('720p', {checked: true}).waitFor();
    await closePopup();
  });

  await test.step('Picking a version plays it', async () => {
    // Playing would have made it Resume, and suggested what played
    await button('Play S01E02').tap();
    await expect(version('SD', {checked: true})).toBeVisible();
    await playVersion('720p');
    await expect
      .poll(() => suggestedFile(user, tvShowEpisode(2)), {timeout: POSITION_SAVE_TIMEOUT})
      .toBe('S01E03 - SysOps and Users.720p.mkv');
  });

  await test.step('Next starts an Episode over, in the same version', async () => {
    await showPlayerControls();
    await screen.getByRole('button', 'Play S01E03–E04').tap();
    // Once the Player saves its position, which would be past 40% if it resumed
    await expect
      .poll(thirdEpisode.watchedPercent, {timeout: POSITION_SAVE_TIMEOUT})
      .toBeLessThan(20);
    expect(await suggestedFile(user, tvShowEpisode(3))).toBe(THIRD_EPISODE_HD_FILE);
  });

  // The mobile app's Player has no address to reload
  if (browser !== undefined) {
    await test.step('A reload resumes the Episode, in the same version', async () => {
      await jumpTo(browser, 200);
      await expect
        .poll(thirdEpisode.watchedPercent, {timeout: POSITION_SAVE_TIMEOUT})
        .toBeGreaterThan(40);
      const percentBeforeReload = await thirdEpisode.watchedPercent();
      if (percentBeforeReload === null) {
        throw new Error('Episode 3 finished before the reload');
      }
      const address = await browser.url();
      await browser.reload();

      // The browser can refuse to play with sound on a page that the User hasn't touched yet, and
      // leaves the video paused. It decides once the video has loaded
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
      // 4% of its 8 minutes is 19 seconds: the page also saves its position as it unloads, but only
      // the few seconds since the last time
      await expect
        .poll(thirdEpisode.watchedPercent, {timeout: POSITION_SAVE_TIMEOUT})
        .toBeGreaterThan(percentBeforeReload + 4);
      expect(await browser.url()).toBe(address);
      expect(await suggestedFile(user, tvShowEpisode(3))).toBe(THIRD_EPISODE_HD_FILE);
    });
  }

  const resume = 'Resume plays another Episode from where the User stopped';
  const fifthEpisode = await test.step(resume, async () => {
    // Before the API plays on a Screen of its own, which would stop the Player
    await showPlayerControls();
    await screen.getByRole('button', 'Back').tap();
    // In the middle of its 4 minutes
    const episode = await stopInEpisode(user, tvShowEpisode(5), /* seconds= */ 120);

    await button('Resume S01E05').tap();
    await playVersion();
    await expect.poll(episode.watchedPercent, {timeout: POSITION_SAVE_TIMEOUT}).toBeGreaterThan(51);
    return episode;
  });

  await test.step('The Player counts down at the end of the Episode, then plays the next', async () => {
    // To the last 25 seconds
    if (browser !== undefined) {
      await jumpTo(browser, 215);
    } else {
      await showPlayerControls();
      // The controls stay while the video is paused, and the Player saves where it is
      await screen.getByRole('button', 'Pause').tap();
      const play = screen.getByRole('button', /^Play$/);
      await play.waitFor();
      const watchedPercent = (await fifthEpisode.watchedPercent()) ?? 0;
      // iOS gives the role of a slider no name to React Native's adjustable views
      const seekBar =
        platform === 'ios' ? screen.getByLabel('Seek') : screen.getByRole('slider', /^Seek/);
      await dragSeekBar(screen, seekBar.first(), {fromPercent: watchedPercent, toPercent: 90});
      await play.tap();
    }
    await expect(button('Cancel')).toBeVisible({timeout: 45_000});
    // Once the next Episode plays, this one comes before it, and is finished
    await expect(screen.getByRole('button', 'Play S01E05')).toBeVisible({timeout: 30_000});
    await expect.poll(fifthEpisode.watchedPercent).toBeNull();
  });

  await test.step('The Player stops once the User plays on another device', async () => {
    await playOnNewScreen(user, tvShowEpisode(5), {kind: 'phone', name: 'Pixel 9'});
    await expect(screen.getByText('Playing somewhere else')).toBeVisible();
    await (platform === 'web' ? screen.getByRole('link', 'Back home') : button('Back home')).tap();
    await expect(screenTitle('Home')).toBeVisible();
  });
});

/** Moves the web Player's video to this second. */
async function jumpTo(browser: Browser, seconds: number): Promise<void> {
  await browser.evaluate((position: number) => {
    const video = document.querySelector('video');
    if (video !== null) {
      video.currentTime = position;
    }
    return null;
  }, seconds);
}

/** Drags the seek bar of the phone's Player from where the video is to another part of it. */
async function dragSeekBar(
  screen: Screen,
  seekBar: Locator,
  {fromPercent, toPercent}: {fromPercent: number; toPercent: number},
): Promise<void> {
  const box = await seekBar.boundingBox();
  if (box === null) {
    throw new Error('the seek bar is off the screen');
  }
  const pointAt = (percent: number) => ({
    x: box.x + (box.width * percent) / 100,
    y: box.y + box.height / 2,
  });
  await screen.swipe({from: pointAt(fromPercent), to: pointAt(toPercent), duration: 1000});
}
