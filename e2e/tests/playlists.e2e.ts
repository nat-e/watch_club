import {expect} from 'e2e';
import {createPlaylist} from '../api.ts';
import {test} from '../fixtures.ts';

test("creating a Playlist from a Movie's page adds the Movie to it", async ({
  signedIn: _,
  button,
  fill,
  openContent,
  openSection,
  platform,
  screen,
  screenTitle,
}) => {
  // The targets of a run share the test database, so each one names its own Playlist
  const playlistName = `Weekend ${platform}`;
  const playlist = new RegExp(`^${playlistName}\\b`);
  const movieTitle = screenTitle('Big Buck Bunny');

  await openContent({title: 'Big Buck Bunny', contentType: 'Movie', year: 2008});

  // Add to playlist is a dialog on web and a sheet on mobile. The mobile card's name goes on with a
  // hint while no Playlist holds the Movie
  const addToPlaylist = screen.getByRole('button', /^Add to playlist\b/);
  // To the bottom: scrolling only until it's visible could stop with it under the tab bar
  await screen.scrollTo('bottom');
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

test("renaming a Playlist can't be saved until its name changes", async ({
  signedIn: _,
  button,
  device,
  fill,
  openSection,
  platform,
  screen,
  screenTitle,
}) => {
  const oldName = `Rainy days ${platform}`;
  const newName = `Sunny days ${platform}`;
  await createPlaylist(oldName);
  // Android's button has no name, and comes after Close
  const save =
    platform === 'android'
      ? screen.getByRole('button').last()
      : button(platform === 'ios' ? 'Done' : 'Save');
  // The mobile field names itself only for accessibility, and has the focus as the screen opens
  const fillName = async (name: string) => {
    if (platform === 'web') {
      await fill('Name', name);
    } else {
      await device.locator('role=text-field focused').fill(name);
    }
  };

  await openSection('Playlists');
  const playlist = new RegExp(`^${oldName}\\b`);
  await screen.getByRole(platform === 'web' ? 'link' : 'button', playlist).tap();
  await screen.getByLabel(`Actions for ${oldName}`).tap();
  const rename =
    platform === 'web'
      ? screen.getByRole('menuitem', 'Rename playlist')
      : button('Rename playlist');
  await rename.tap();

  await expect(save).toBeDisabled();
  await fillName(newName);
  await expect(save).toBeEnabled();
  await fillName(oldName);
  await expect(save).toBeDisabled();

  // TODO: Save on iOS too once WC-212 is fixed: renaming a Playlist sometimes crashes the app there
  if (platform === 'ios') {
    await button('Cancel').tap();
    await expect(screenTitle(oldName)).toBeVisible();
    return;
  }
  await fillName(newName);
  await save.tap();
  await expect(screenTitle(newName)).toBeVisible();
});
