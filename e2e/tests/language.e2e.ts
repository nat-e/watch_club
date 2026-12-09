import {afterEach, expect} from 'e2e';
import {setAdminLocale} from '../api.ts';
import {test} from '../fixtures.ts';

// The test changes the Instance Administrator's language, whom the next tests sign in as
afterEach(async () => {
  await setAdminLocale('en-US');
});

test('choosing French shows the app in French', async ({
  signedIn: _,
  openAccountItem,
  openSection,
  platform,
  screen,
  screenTitle,
}) => {
  await openAccountItem('Settings');
  // A field to save on web, and a screen that saves the choice on mobile
  if (platform === 'web') {
    await screen.getByRole('combobox', 'Language').tap();
    await screen.getByRole('option', 'French').tap();
    await screen.getByRole('button', 'Save').first().tap();
  } else {
    await screen.getByRole('button', /^Language,/).tap();
    await screen.getByRole('button', 'French').tap();
  }
  await openSection('Accueil');

  await expect(screenTitle('Accueil')).toBeVisible();
});
