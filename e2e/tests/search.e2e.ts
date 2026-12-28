import {expect} from 'e2e';
import {test} from '../fixtures.ts';

test('searching finds a Movie, in the Library or not, and opens its page', async ({
  signedIn: _,
  app,
  contentTitle,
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
  // On web, the search field's own tests check that it starts on Browse's Content Type
  if (platform !== 'web') {
    const books = screen.getByRole('radio', 'Books', {checked: true});
    await screen.getByRole('radio', 'Books').tap();
    await books.waitFor();
    await screen.getByLabel('Search').tap();
    await screen.getByRole('textbox', 'Search').waitFor();
    await expect(books).toBeVisible();
    await screen.getByRole('radio', 'Movies').tap();
    await screen.getByRole('radio', 'Movies', {checked: true}).waitFor();
    if (platform === 'android') {
      // Android's own Back only closes the keyboard at first
      await screen.getByRole('button', 'Navigate up').tap();
    } else {
      await app.back();
    }
    await screenTitle('Browse').waitFor();
    await expect(books).toBeVisible();

    await screen.getByRole('radio', 'Movies').tap();
    await screen.getByLabel('Search').tap();
  }
  const resultRole = platform === 'web' ? 'link' : 'button';

  // The dev catalog doesn't have it
  await search('Nosferatu');
  const notInLibrary = screen.getByRole(resultRole, /^Nosferatu,? Movie\W+1922/);
  await expect(notInLibrary).toBeVisible();
  await screen.getByRole(platform === 'web' ? 'button' : 'checkbox', 'On WatchClub').tap();
  await expect(screen.getByText(/^We didn't find anything for/)).toBeVisible();
  await expect(notInLibrary).not.toBeVisible();

  await search('Big Buck Bunny');
  await screen.getByRole(resultRole, /^Big Buck Bunny,? Movie\W+2008/).tap();
  await expect(contentTitle('Big Buck Bunny')).toBeVisible();
});
