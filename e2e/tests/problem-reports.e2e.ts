import {expect, type Locator, type Screen} from 'e2e';
import {findProblemReport, stopInEpisode} from '../api.ts';
import {test} from '../fixtures.ts';

/** The TMDB ID of BBS: The Documentary, whose Episodes 5 and 6 the dev catalog has */
const TV_SHOW_TMDB_ID = '84836';

test('A User reports a problem from the Player, which the Instance Administrator archives', async ({
  signedIn: _,
  button,
  openAccountItem,
  openContent,
  platform,
  playVersion,
  screen,
}) => {
  // The targets of a run share the test database, so each one writes its own details
  const details = `The music comes late after the break, on ${platform}`;
  // Its video lasts 4 minutes
  await stopInEpisode(TV_SHOW_TMDB_ID, /* episodeNumber= */ 5, /* seconds= */ 60);
  await openContent({title: 'BBS: The Documentary', contentType: 'TV show', year: 2005});
  await button('Resume S01E05').tap();
  await playVersion();
  await screen.getByRole('button', 'Pause').waitFor({timeout: 30_000});
  // The web Player's button already says Pause while the video loads
  await expect(screen.getByText(/^1:0\d( \/ 4:0\d)?$/).first()).toBeVisible({timeout: 30_000});

  await screen.getByRole('button', 'Report a problem').tap();
  await sendReport({screen, button, platform}, 'Audio', details);

  const report = await findProblemReport(details);
  expect(report).toMatchObject({category: 'audio', quality: expect.stringMatching(/^Auto/)});
  expect(report?.positionSeconds).toBeGreaterThanOrEqual(60);
  // The video stays paused after
  await expect(screen.getByRole('button', /^Play$/)).toBeVisible();

  if (platform !== 'web') {
    // The Instance Administrator reads it in the web app
    return;
  }
  await screen.getByRole('button', 'Back').tap();
  await openAccountItem('Problem reports');
  await expect(screen.getByText(details)).toBeVisible();
  await expect(screen.getByRole('link', /^Play at 1:\d\d$/)).toBeVisible();
  await button('Archive').tap();
  await expect(screen.getByText('Report archived.')).toBeVisible();
  await expect(screen.getByText(details)).not.toBeVisible();

  await screen.getByRole('radio', 'Archived').tap();
  await expect(screen.getByText(details)).toBeVisible();
  await expect(button('Archive')).not.toBeVisible();
});

test('A User reports a problem with what the TV plays from the Remote, which goes on', async ({
  signedIn: _,
  button,
  openSection,
  platform,
  playOnScreen,
  screen,
}) => {
  const details = `It's the wrong episode, on ${platform}`;
  await openSection('Browse');
  await playOnScreen({
    kind: 'tv',
    screenName: 'Living Room',
    tvShowTmdbId: TV_SHOW_TMDB_ID,
    episodeNumber: 5,
    positionSeconds: 0,
  });
  await screen
    .getByRole(platform === 'web' ? 'link' : 'button', /BBS: The Documentary.*Living Room/)
    .tap();

  await screen.getByRole('button', 'Report a problem').tap();
  await sendReport({screen, button, platform}, 'Wrong video', details);

  expect(await findProblemReport(details)).toMatchObject({
    category: 'wrong_video',
    device: 'Living Room',
    subtitles: 'Off',
  });
  // It still plays. The Screen bar under the phone's Remote has the button too
  await expect(screen.getByRole('button', 'Pause').first()).toBeVisible();
});

/** Picks what's wrong in the form that reports a problem, writes the details, and sends it. */
async function sendReport(
  {
    screen,
    button,
    platform,
  }: {
    screen: Screen;
    button: (label: string) => Locator;
    platform: 'web' | 'ios' | 'android';
  },
  category: string,
  details: string,
): Promise<void> {
  // UI Automator sees Compose's rows and fields unnamed
  const categoryRow =
    platform === 'android'
      ? screen.getByText(category)
      : screen.getByRole(platform === 'web' ? 'radio' : 'button', category);
  await categoryRow.tap();
  const detailsField = screen.getByRole('textbox');
  if (platform === 'web') {
    // It would play the video outside the form
    await detailsField.press('k');
  }
  await detailsField.fill(details);

  const send = button('Send report');
  await send.tap();
  // UI Automator doesn't see toasts
  if (platform !== 'android') {
    await expect(screen.getByText(/^Thanks!/)).toBeVisible();
  }
  await expect(send).not.toBeVisible();
}
