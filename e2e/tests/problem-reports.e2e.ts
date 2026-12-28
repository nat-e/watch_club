import {expect} from 'e2e';
import {ADMIN, findProblemReport, stopInEpisode} from '../api.ts';
import {TV_SHOW, tvShowEpisode} from '../catalog.ts';
import {test} from '../fixtures.ts';

test('A User reports a problem from the Player, which the Instance Administrator archives', async ({
  signedIn: _,
  button,
  openAccountItem,
  openContent,
  platform,
  reportProblem,
  screen,
  showPlayerControls,
  signIn,
  user,
}) => {
  // The tests of a run, and their retries, share the test database
  const details = `The music comes late after the break, says ${user.username}`;
  // A second into its Intro, which its chapters say lasts from 44 to 61 seconds of 240
  const episode = await stopInEpisode(user, tvShowEpisode(8), /* seconds= */ 45);

  await test.step('Play plays an Episode with one version without asking', async () => {
    await openContent(TV_SHOW);
    await button('Resume S01E08').tap();
    await button('Skip intro').waitFor({timeout: 30_000});
  });

  await test.step('The Player skips the Intro', async () => {
    await button('Skip intro').tap();
    // Too soon for the button to leave by itself, as the Intro ends
    await expect(button('Skip intro')).not.toBeVisible({timeout: 5_000});
    // Too soon for a video that only played on: it would take 15 seconds
    await expect.poll(episode.watchedPercent, {timeout: 10_000}).toBeGreaterThanOrEqual(25);
  });

  await test.step('Reporting a problem sends what plays, and pauses the video', async () => {
    await showPlayerControls();
    await reportProblem('Audio', details);

    const report = await findProblemReport(details);
    expect(report).toMatchObject({category: 'audio', quality: expect.stringMatching(/^Auto/)});
    expect(report?.positionSeconds).toBeGreaterThanOrEqual(60);
    await expect(screen.getByRole('button', /^Play$/)).toBeVisible();
  });

  if (platform !== 'web') {
    // The Instance Administrator reads it in the web app
    return;
  }

  await test.step('The Instance Administrator reads the report, and archives it', async () => {
    await screen.getByRole('button', 'Back').tap();
    await openAccountItem('Sign out');
    await signIn(ADMIN);
    await openAccountItem('Problem reports', ADMIN.username);
    await expect(screen.getByText(details)).toBeVisible();
    await expect(screen.getByRole('link', /^Play at 1:\d\d$/)).toBeVisible();
    await button('Archive').tap();
    await expect(screen.getByText('Report archived.')).toBeVisible();
    await expect(screen.getByText(details)).not.toBeVisible();

    await screen.getByRole('radio', 'Archived').tap();
    await expect(screen.getByText(details)).toBeVisible();
    await expect(button('Archive')).not.toBeVisible();
  });
});
