import {expect} from 'e2e';
import {test} from '../fixtures.ts';

/** The TMDB ID of BBS: The Documentary, whose Episodes 5 and 6 the dev catalog has */
const TV_SHOW_TMDB_ID = '84836';

test('The Remote controls the TV that the User cast to from another device', async ({
  signedIn: _,
  castToTv,
  openSection,
  platform,
  screen,
  screenTitle,
}) => {
  const tvBar = screen.getByRole(
    platform === 'web' ? 'link' : 'button',
    /BBS: The Documentary.*Living Room/,
  );
  await openSection('Browse');

  // The app is open: nothing reloads it
  await castToTv({tvName: 'Living Room', tvShowTmdbId: TV_SHOW_TMDB_ID, episodeNumber: 5});
  await tvBar.tap();
  await expect(screen.getByText('Playing on')).toBeVisible();
  await expect(screen.getByText('Artscene')).toBeVisible();

  await screen.getByRole('button', 'Pause').tap();
  await expect(screen.getByText('Paused on')).toBeVisible();
  await screen.getByRole('button', /^HPAC/).tap();
  await expect(screen.getByRole('button', /^HPAC/)).not.toBeVisible();

  await screen.getByRole('button', /^Stop casting/).tap();
  await expect(screenTitle('Home')).toBeVisible();
  await expect(tvBar).not.toBeVisible();
});

test('Play plays on the TV that the User is on, and opens the Remote', async ({
  signedIn: _,
  button,
  castToTv,
  openContent,
  platform,
  screen,
}) => {
  await castToTv({tvName: 'Living Room', tvShowTmdbId: TV_SHOW_TMDB_ID, episodeNumber: 5});

  await openContent({title: 'BBS: The Documentary', contentType: 'TV show', year: 2005});
  const play =
    platform === 'web' ? screen.getByRole('link', /S01E\d+ on TV$/) : button(/S01E\d+ on TV$/);
  await play.tap();

  await expect(screen.getByText('Playing on')).toBeVisible();
  await screen.getByRole('button', 'Close the Remote').tap();
  await expect(play).toBeVisible();
});
