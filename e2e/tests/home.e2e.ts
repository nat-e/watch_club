import {randomUUID} from 'node:crypto';
import {expect} from 'e2e';
import {playEpisodeAsNewUser} from '../api.ts';
import {test} from '../fixtures.ts';

/** The TMDB ID of BBS: The Documentary, whose Episodes the dev catalog has */
const TV_SHOW_TMDB_ID = '84836';

test('Home shows what another User watches, then that they finished it', async ({
  signedIn: _,
  platform,
  screen,
  screenTitle,
}) => {
  const username = `lea_${randomUUID().slice(0, 8)}`;
  const contentRole = platform === 'web' ? 'link' : 'button';

  // Home is already open: nothing reloads it
  const episode = await playEpisodeAsNewUser(TV_SHOW_TMDB_ID, /* episodeNumber= */ 5, username);
  const watchingNow = screen.getByRole(
    contentRole,
    new RegExp(`BBS: The Documentary\\W*${username} · S01E05`),
  );
  await screen.scrollUntilVisible(watchingNow);

  await episode.finish();
  const activity = screen.getByText(`${username} watched BBS: The Documentary S01E05`);
  await screen.scrollUntilVisible(activity);

  // The Activity Feed comes last on Home, after what the Instance Administrator continues
  await screen
    .getByRole(contentRole, /^BBS: The Documentary$/)
    .last()
    .tap();
  await expect(screenTitle('BBS: The Documentary')).toBeVisible();
});
