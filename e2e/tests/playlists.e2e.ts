import {expect} from 'e2e';
import {test} from '../fixtures.ts';

test('A User makes a Playlist from a Movie, then renames it', async ({
  signedIn: _,
  button,
  closePopup,
  openContent,
  openSection,
  platform,
  screen,
  screenTitle,
}) => {
  const playlist = /^Weekend\b/;
  const rowRole = platform === 'web' ? 'link' : 'button';

  await test.step('Searching the Library finds the Movie, and opens its page', async () => {
    await openContent({title: 'Big Buck Bunny', contentType: 'Movie', year: 2008});
  });

  await test.step('Adding the Movie to a new Playlist creates it', async () => {
    // To the bottom: scrolling only until it's visible could stop with it under the tab bar
    await screen.scrollTo('bottom');
    // The mobile card's name goes on with a hint while no Playlist holds the Movie
    await screen.getByRole('button', /^Add to playlist\b/).tap();
    await screenTitle('Add Big Buck Bunny to a playlist').waitFor();
    const nameField = screen.getByRole('textbox');
    await nameField.fill('Weekend');
    await button('Create').tap();

    // Once the Playlist is created with the Movie, the field empties, and the Playlist shows ticked
    await expect(nameField).toBeEmpty();
    switch (platform) {
      case 'web':
        await screen.getByRole('checkbox', playlist, {checked: true}).waitFor();
        break;
      case 'ios':
        await screen.getByRole('button', playlist, {selected: true}).waitFor();
        break;
      // Its checkboxes have no name, beside the texts of their rows. The new Playlist's comes last
      case 'android':
        await screen.getByText('Weekend').waitFor();
        await expect(screen.getByRole('checkbox').last()).toBeChecked();
        break;
    }
    await (platform === 'android' ? closePopup() : button('Done').tap());
    // The page is scrolled down: the heading that `contentTitle` looks for is off screen
    await screenTitle('Big Buck Bunny').waitFor();
  });

  await test.step('The Playlist holds the Movie', async () => {
    await openSection('Playlists');
    await screen.getByRole(rowRole, playlist).tap();
    await expect(screenTitle('Weekend')).toBeVisible();
    // The web app shows the Playlist beside the list, and the mobile app on a screen of its own
    await expect(
      platform === 'web'
        ? screen.getByRole('region', 'Weekend').getByRole('link', 'Big Buck Bunny')
        : screen.getByRole('button', /^Big Buck Bunny\b/),
    ).toBeVisible();
  });

  await test.step('Renaming the Playlist shows its new name', async () => {
    await screen.getByLabel('Actions for Weekend').tap();
    await (platform === 'web'
      ? screen.getByRole('menuitem', 'Rename playlist')
      : button('Rename playlist')
    ).tap();

    // Android's button has no name, and comes after Close
    const save =
      platform === 'android'
        ? screen.getByRole('button').last()
        : button(platform === 'ios' ? 'Done' : 'Save');
    await expect(save).toBeDisabled();
    await screen.getByRole('textbox').fill('Rainy days');
    await save.tap();
    await expect(screenTitle('Rainy days')).toBeVisible();
  });
});
