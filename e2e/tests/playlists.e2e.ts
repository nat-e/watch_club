import {expect} from 'e2e';
import {test} from '../fixtures.ts';

test("creating a Playlist from a Movie's page adds the Movie to it", async ({
  signedIn: _,
  button,
  fill,
  openSection,
  platform,
  screen,
  screenTitle,
}) => {
  // The targets of a run share the test database, so each one names its own Playlist
  const playlistName = `Weekend ${platform}`;
  const playlist = new RegExp(`^${playlistName}\\b`);
  const movieTitle = screenTitle('Big Buck Bunny');

  // The Movie's page, which a search opens, as in search.e2e.ts
  await openSection('Browse');
  if (platform === 'web') {
    await screen.getByRole('combobox', 'Search').fill('Big Buck Bunny');
    await screen.getByRole('combobox', 'Search').press('Enter');
  } else {
    await screen.getByRole('button', 'Search').tap();
    await screen.getByRole('textbox', 'Search').fill('Big Buck Bunny');
  }
  await screen
    .getByRole(platform === 'web' ? 'link' : 'button', /^Big Buck Bunny,? Movie\W+2008/)
    .tap();
  await movieTitle.waitFor();

  // Add to playlist is a dialog on web and a sheet on mobile. The mobile card's name goes on with a
  // hint while no Playlist holds the Movie
  const addToPlaylist = screen.getByRole('button', /^Add to playlist\b/);
  await screen.scrollUntilVisible(addToPlaylist);
  await addToPlaylist.tap();
  await screenTitle('Add Big Buck Bunny to a playlist').waitFor();
  await fill('New playlist', playlistName);
  await button('Create').tap();
  // The new Playlist shows among the others, ticked, once it's created with the Movie
  const tickedPlaylist =
    platform === 'web'
      ? screen.getByRole('checkbox', playlist, {checked: true})
      : screen.getByRole('button', playlist, {selected: true});
  await tickedPlaylist.waitFor();
  await button('Done').tap();
  await movieTitle.waitFor();
  await openSection('Playlists');
  await screen.getByRole(platform === 'web' ? 'link' : 'button', playlist).tap();

  await expect(screenTitle(playlistName)).toBeVisible();
  // The web app shows the Playlist beside the list, and the mobile app on a screen of its own
  await expect(
    platform === 'web'
      ? screen.getByRole('region', playlistName).getByRole('link', 'Big Buck Bunny')
      : screen.getByRole('button', /^Big Buck Bunny\b/),
  ).toBeVisible();
});
