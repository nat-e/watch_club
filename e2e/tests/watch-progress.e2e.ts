import {expect} from 'e2e';
import {watchOnlyEpisode} from '../api.ts';
import {test} from '../fixtures.ts';

/** The TMDB ID of BBS: The Documentary, whose Episode 7 the dev catalog lacks */
const TV_SHOW_TMDB_ID = '84836';

test('Play waits for a missing Episode, until the TV Show is marked as watched', async ({
  signedIn: _,
  button,
  openContent,
  platform,
  screen,
}) => {
  await watchOnlyEpisode(TV_SHOW_TMDB_ID, 6);

  await openContent({title: 'BBS: The Documentary', contentType: 'TV show', year: 2005});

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
