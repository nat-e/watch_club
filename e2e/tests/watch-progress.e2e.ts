import {expect} from 'e2e';
import {watchOnlyEpisode} from '../api.ts';
import {test} from '../fixtures.ts';

/** The TMDB ID of BBS: The Documentary, whose Episode 7 the dev catalog lacks */
const TV_SHOW_TMDB_ID = '84836';

test('Play waits for a missing Episode, until the TV Show is marked as watched', async ({
  signedIn: _,
  button,
  openSection,
  platform,
  screen,
  screenTitle,
}) => {
  await watchOnlyEpisode(TV_SHOW_TMDB_ID, 6);

  // The TV Show's page, which a search opens, as in search.e2e.ts
  await openSection('Browse');
  if (platform === 'web') {
    await screen.getByRole('combobox', 'Search').fill('BBS: The Documentary');
    await screen.getByRole('combobox', 'Search').press('Enter');
  } else {
    await screen.getByRole('button', 'Search').tap();
    await screen.getByRole('textbox', 'Search').fill('BBS: The Documentary');
  }
  await screen
    .getByRole(platform === 'web' ? 'link' : 'button', /^BBS: The Documentary,? TV show\W+2005/)
    .tap();
  await screenTitle('BBS: The Documentary').waitFor();

  await expect(button('Play S01E07')).toBeVisible();
  await expect(screen.getByText("S01E07 isn't available yet.").first()).toBeVisible();

  await screen.getByRole('button', 'Mark as watched').tap();
  await expect(screen.getByRole('button', 'Watched')).toBeVisible();
  // After the last Episode, Play starts over
  await expect(
    platform === 'web' ? screen.getByRole('link', 'Play S01E01') : button('Play S01E01'),
  ).toBeVisible();

  // Every Episode is, then the TV Show isn't once one of them isn't
  await screen.getByRole('button', 'Episodes').tap();
  const firstEpisodeCheck = screen.getByRole(
    platform === 'web' ? 'button' : 'checkbox',
    'Watched episode 1',
  );
  await firstEpisodeCheck.tap();
  await expect(screen.getByRole('button', 'Mark as watched').first()).toBeVisible();
});
