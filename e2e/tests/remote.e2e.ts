import {expect} from 'e2e';
import {findProblemReport, stopInEpisode, suggestedFile} from '../api.ts';
import {TV_SHOW, tvShowEpisode} from '../catalog.ts';
import {test} from '../fixtures.ts';

test('The Remote controls what plays on another Screen', {timeout: 300_000}, async ({
  signedIn: _,
  app,
  button,
  openContent,
  openSection,
  platform,
  playOnScreen,
  playVersion,
  screen,
  screenTitle,
  sendProblemReport,
  user,
}) => {
  const screenBar = (screenName: string) =>
    screen.getByRole(
      platform === 'web' ? 'link' : 'button',
      new RegExp(`BBS: The Documentary.*${screenName}`),
    );
  const pause = screen.getByRole('button', 'Pause');
  const play = screen.getByRole('button', /^Play$/);

  const tv = await test.step('The Screen bar shows what the TV plays', async () => {
    await openSection('Browse');
    // The app is already open: nothing reloads it
    const livingRoom = await playOnScreen({
      ...tvShowEpisode(5),
      kind: 'tv',
      screenName: 'Living Room',
      positionSeconds: 0,
    });
    // An Emulator is slow to show it just after signing in
    await expect(screenBar('Living Room')).toBeVisible({timeout: 30_000});
    return livingRoom;
  });

  if (platform !== 'web') {
    await test.step('The Screen bar leaves with the tabs while You is open', async () => {
      await screen.getByRole('button', 'You').tap();
      await expect(button('Sign out')).toBeVisible();
      await expect(screenBar('Living Room')).not.toBeVisible();
      await app.back();
      await expect(screenBar('Living Room')).toBeVisible();
    });
  }

  await test.step('The version picked from the Episodes plays on the TV', async () => {
    await openContent(TV_SHOW);
    await screen.getByRole('button', 'Episodes').tap();
    await screen.getByRole('button', platform === 'web' ? 'Play episode 2' : /S01E02/).tap();
    await playVersion('720p');

    await expect(screen.getByRole('button', 'Stop on Living Room')).toBeVisible();
    await expect(screen.getByText('SysOps and Users').first()).toBeVisible();
    await expect
      .poll(() => suggestedFile(user, tvShowEpisode(2)))
      .toBe('S01E03 - SysOps and Users.720p.mkv');
  });

  await test.step('The Remote pauses the TV, and plays what comes next', async () => {
    // The buttons follow what the Screen says it does
    await pause.tap();
    await expect(play).toBeVisible();
    const upNext = screen.getByRole('button', /^Artscene/);
    await upNext.tap();
    await expect(upNext).not.toBeVisible();
  });

  await test.step('Reporting a problem says what the TV plays, which goes on', async () => {
    // The tests of a run, and their retries, share the test database
    const details = `It's the wrong episode, says ${user.username}`;
    await screen.getByRole('button', 'Report a problem').tap();
    await sendProblemReport('Wrong video', details);

    expect(await findProblemReport(details)).toMatchObject({
      category: 'wrong_video',
      device: 'Living Room',
      subtitles: 'Off',
    });
    await expect(pause.first()).toBeVisible();
  });

  await test.step('Stop stops the TV, and leaves the Remote', async () => {
    await screen.getByRole('button', 'Stop on Living Room').tap();
    await expect(screenTitle('Home')).toBeVisible();
    await expect(screenBar('Living Room')).not.toBeVisible();
    await expect.poll(tv.hasStopped).toBe(true);
  });

  await test.step('Watch here goes on with what a browser plays', async () => {
    const episode = await stopInEpisode(user, tvShowEpisode(5), /* seconds= */ 10);
    const firefox = await playOnScreen({
      ...tvShowEpisode(5),
      kind: 'browser',
      screenName: 'Firefox on Linux',
      positionSeconds: 120,
    });
    // From the Screen bar: its video would go on meanwhile
    await pause.tap();
    await expect(play).toBeVisible();

    await screenBar('Firefox on Linux').tap();
    await screen.getByRole('button', 'Watch here').tap();
    await expect.poll(firefox.hasStopped).toBe(true);
    // Half the video, plus the 10 seconds that a Player reports its position after
    await expect.poll(episode.watchedPercent, {timeout: 60_000}).toBeGreaterThan(50);
    expect(await episode.watchedPercent()).toBeLessThan(65);
  });
});
