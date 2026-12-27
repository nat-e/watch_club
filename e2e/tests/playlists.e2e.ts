import {randomUUID} from 'node:crypto';
import {expect} from 'e2e';
import {ADMIN, createPlaylist} from '../api.ts';
import {test} from '../fixtures.ts';

test("creating a Playlist from a Movie's page adds the Movie to it", async ({
  signedIn: _,
  button,
  device,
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
  switch (platform) {
    case 'web':
      await screen.getByRole('checkbox', playlist, {checked: true}).waitFor();
      break;
    case 'ios':
      await screen.getByRole('button', playlist, {selected: true}).waitFor();
      break;
    // Its checkboxes have no name, beside the texts of their rows. The new Playlist comes last, and
    // its text tells it from the field, which holds the same name until it's created
    case 'android':
      await device.locator(`role=text label="${playlistName}"`).waitFor();
      await expect(screen.getByRole('checkbox').last()).toBeChecked();
      break;
  }
  await (platform === 'android' ? screen.getByLabel('Close') : button('Done')).tap();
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
  const nameField = screen.getByRole('textbox');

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
  await nameField.fill(newName);
  await expect(save).toBeEnabled();
  await nameField.fill(oldName);
  await expect(save).toBeDisabled();

  await nameField.fill(newName);
  await save.tap();
  await expect(screenTitle(newName)).toBeVisible();
});

// Only on Android could a row take the touch from its list
test('scrolling a Playlist goes on when the finger drifts sideways', {
  platforms: ['android'],
}, async ({signedOut: _, openSection, screen, signIn}) => {
  // The retries share the test database: each creates its own Playlist
  const playlistName = `Long list ${randomUUID().slice(0, 8)}`;
  // More Movies than a phone shows at once
  await createPlaylist(playlistName, /* movieCount= */ 20);

  // Only now: every tab loads as the User signs in, and opening Playlists doesn't load it again
  await signIn(ADMIN);
  await openSection('Playlists');
  const playlist = screen.getByRole('button', new RegExp(`^${playlistName}\\b`));
  await screen.scrollUntilVisible(playlist);
  await playlist.tap();

  const firstRowName = await screen
    .getByRole('button', /· Movie$/)
    .first()
    .getAttribute('label');
  if (firstRowName === null) {
    throw new Error("the Playlist's first row has no name");
  }
  const firstRow = screen.getByRole('button', firstRowName);

  // The first touch of a row since the app started is slow, and its drag could still swipe the row.
  // This one pulls down the list, which is at its top already
  await screen.swipe({from: {x: '50%', y: '40%'}, to: {x: '50%', y: '60%'}});
  await expect(firstRow).toBeInViewport();

  // Up half the screen, drifting left by more than it takes to swipe a row
  await screen.swipe({from: {x: '60%', y: '75%'}, to: {x: '45%', y: '25%'}, duration: 400});
  await expect(firstRow).not.toBeInViewport();
});
