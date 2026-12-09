import {expect} from 'e2e';
import {test} from '../fixtures.ts';

test('searching finds a Movie, which opens its page', async ({
  signedIn: _,
  openSection,
  platform,
  screen,
  screenTitle,
}) => {
  await openSection('Browse');
  // The web app searches from Browse's field, and the mobile app from a search bar it opens
  if (platform === 'web') {
    await screen.getByRole('combobox', 'Search').fill('Big Buck Bunny');
    await screen.getByRole('combobox', 'Search').press('Enter');
  } else {
    await screen.getByRole('button', 'Search').tap();
    await screen.getByRole('textbox', 'Search').fill('Big Buck Bunny');
  }
  const result = /^Big Buck Bunny,? Movie\W+2008/;
  await screen.getByRole(platform === 'web' ? 'link' : 'button', result).tap();

  await expect(screenTitle('Big Buck Bunny')).toBeVisible();
});
