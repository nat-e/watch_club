import {expect} from 'e2e';
import {type TvCast, test} from '../fixtures.ts';

/** The TMDB ID of BBS: The Documentary, whose Episodes 5 and 6 the dev catalog has */
const TV_SHOW_TMDB_ID = '84836';

/** The Episode that plays on the TV as each test starts */
const CAST: TvCast = {tvName: 'Living Room', tvShowTmdbId: TV_SHOW_TMDB_ID, episodeNumber: 5};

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

  // The app is already open: nothing reloads it
  await castToTv(CAST);
  await tvBar.tap();
  await expect(screen.getByText('Artscene').first()).toBeVisible();

  // The buttons follow what the TV says it does
  await screen.getByRole('button', 'Pause').tap();
  await expect(screen.getByRole('button', 'Play')).toBeVisible();
  const upNext = screen.getByRole('button', /^HPAC/);
  await upNext.tap();
  await expect(upNext).not.toBeVisible();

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
  await castToTv(CAST);
  await openContent({title: 'BBS: The Documentary', contentType: 'TV show', year: 2005});

  const label = /S01E\d+ on TV$/;
  const play = platform === 'web' ? screen.getByRole('link', label) : button(label);
  await play.tap();
  await expect(screen.getByRole('button', /^Stop casting/)).toBeVisible();

  await screen.getByLabel('Close the Remote').first().tap();
  await expect(play).toBeVisible();
});
