import {afterEach, expect} from 'e2e';
import {setAdminLocale} from '../api.ts';
import {test} from '../fixtures.ts';

// Each test changes the Instance Administrator's language, whom the next tests sign in as
afterEach(async () => {
  await setAdminLocale('en-US');
});

for (const {language, saved, settings, you, home} of [
  {
    language: 'French',
    saved: 'Ta langue est enregistrée',
    settings: 'Paramètres',
    you: 'Moi',
    home: 'Accueil',
  },
  {
    language: 'Polish',
    saved: 'Zapisano język',
    settings: 'Ustawienia',
    you: 'Ty',
    home: 'Strona główna',
  },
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
      // Saving goes back to Settings. The screens below were already open, in the last language
      await expect(screenTitle(settings)).toBeVisible();
      // The toast covers the back button on iOS
      await expect(screen.getByText(saved).first()).toBeVisible();
      await expect(screen.getByText(saved).first()).not.toBeVisible({timeout: 10_000});
      await app.back();
      await expect(screenTitle(you)).toBeVisible();
      await app.back();
    }

    await expect(screenTitle(home)).toBeVisible();
  });
}
