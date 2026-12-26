import {afterEach, expect} from 'e2e';
import {setAdminLocale} from '../api.ts';
import {test} from '../fixtures.ts';

// Each test changes the Instance Administrator's language, whom the next tests sign in as
afterEach(async () => {
  await setAdminLocale('en-US');
});

for (const {language, home} of [
  {language: 'French', home: 'Accueil'},
  {language: 'Polish', home: 'Strona główna'},
]) {
  test(`choosing ${language} shows the app in ${language}`, async ({
    signedIn: _,
    button,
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
      await screen.getByRole('option', language).tap();
      await button('Save').first().tap();
    } else {
      await button(/^Language\b/).tap();
      await button(language).tap();
    }
    await openSection(home);

    await expect(screenTitle(home)).toBeVisible();
  });
}
