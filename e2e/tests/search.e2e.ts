import {expect} from 'e2e';
import {test} from '../fixtures.ts';

test('searching finds a Movie, in the Library or not, and opens its page', async ({
  signedIn: _,
  device,
  openSection,
  platform,
  screen,
  screenTitle,
}) => {
  await openSection('Browse');
  // The web app searches from Browse's field, whose results Enter opens on a page, and the mobile
  // app from a search bar it opens
  const search = async (title: string) => {
    if (platform === 'web') {
      await screen.getByRole('combobox', 'Search').fill(title);
      await screen.getByRole('combobox', 'Search').press('Enter');
    } else {
      // The screen's only text field, whose name on Android is its text once it has some
      await screen.getByRole('textbox').fill(title);
    }
  };
  if (platform !== 'web') {
    await screen.getByRole('button', 'Search').tap();
  }
  const resultRole = platform === 'web' ? 'link' : 'button';

  // The dev catalog doesn't have it
  await search('Nosferatu');
  const notInLibrary = screen.getByRole(resultRole, /^Nosferatu,? Movie\W+1922/);
  await expect(notInLibrary).toBeVisible();
  await screen.getByRole(platform === 'web' ? 'button' : 'checkbox', 'On WatchClub').tap();
  if (platform === 'ios') {
    // The keyboard covers the message, in the middle of the screen
    await device.dismissKeyboard();
  }
  await expect(screen.getByText(/^We didn't find anything for/)).toBeVisible();
  await expect(notInLibrary).not.toBeVisible();

  await search('Big Buck Bunny');
  await screen.getByRole(resultRole, /^Big Buck Bunny,? Movie\W+2008/).tap();
  await expect(screenTitle('Big Buck Bunny')).toBeVisible();
});
