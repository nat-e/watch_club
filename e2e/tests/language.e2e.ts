import {afterEach, expect} from 'e2e';
import {setAdminLocale} from '../api.ts';
import {test} from '../fixtures.ts';

// Each test changes the Instance Administrator's language, whom the next tests sign in as
afterEach(async () => {
  await setAdminLocale('en-US');
});

for (const {language, home, you, settings} of [
  {language: 'French', home: 'Accueil', you: 'Moi', settings: 'Paramètres'},
  {language: 'Polish', home: 'Strona główna', you: 'Ty', settings: 'Ustawienia'},
]) {
  test(`choosing ${language} shows the app in ${language}`, async ({
    signedIn: _,
    app,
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
      await openSection(home);
    } else {
      await button(/^Language\b/).tap();
      await button(language).tap();
      // The screens it goes back through were already open, in the last language
      for (const title of [settings, you]) {
        await app.back();
        await expect(screenTitle(title)).toBeVisible();
      }
      await app.back();
    }

    await expect(screenTitle(home)).toBeVisible();
  });
}
