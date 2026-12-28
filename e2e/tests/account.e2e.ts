import {expect} from 'e2e';
import {test} from '../fixtures.ts';

/** The sections of the mobile app, in the order of its tab bar */
const SECTIONS = ['Home', 'Browse', 'Playlists', 'Inbox', 'Requests'];

test('A User signs in, changes their language, then signs out', async ({
  signedOut: _,
  app,
  button,
  device,
  openAccountItem,
  openSection,
  platform,
  screen,
  screenTitle,
  signIn,
  user,
}) => {
  const avatar = screen.getByRole('button', 'You');
  const tabs = screen.getByRole('tab');

  await test.step('A wrong password shows an error', async () => {
    await signIn({...user, password: 'wrong password'});
    await expect(screen.getByText('Wrong username or password')).toBeVisible();
  });

  await test.step('Signing in opens Home', async () => {
    await signIn(user);
    await expect(screenTitle('Home')).toBeVisible({timeout: 30_000});
  });

  if (platform !== 'web') {
    await test.step('The avatar of each tab opens You over the tabs', async () => {
      for (const section of SECTIONS) {
        await openSection(section);
        await avatar.tap();
        await expect(button('Sign out')).toBeVisible();
        await expect(tabs).toHaveCount(0);
        await app.back();
        await expect(tabs).toHaveCount(SECTIONS.length);
      }
    });

    await test.step('A link opens a page of Settings over the tabs', async () => {
      await device.openLink('watchclub://settings/language');
      await expect(screenTitle('Language')).toBeVisible();
      await app.back();
      await expect(tabs).toHaveCount(SECTIONS.length);
    });
  }

  await test.step('Choosing French shows the app in French', async () => {
    await openAccountItem('Settings');
    // A field to save on web, and a screen that saves the choice on mobile
    if (platform === 'web') {
      await screen.getByRole('combobox', 'Language').tap();
      await screen.getByRole('option', 'French').tap();
      await button('Save').first().tap();
      await openSection('Accueil');
      await expect(screenTitle('Accueil')).toBeVisible();
    } else {
      await button(/^Language\b/).tap();
      await button('French').tap();
      // Saving goes back to Settings, which was already open in English
      await expect(screenTitle('Paramètres')).toBeVisible();
      // The toast covers the back button on iOS
      await expect(screen.getByText('Ta langue est enregistrée').first()).not.toBeVisible({
        timeout: 10_000,
      });
      await app.back();
    }
  });

  await test.step('Signing out returns to the sign-in screen', async () => {
    if (platform === 'web') {
      await openAccountItem('Se déconnecter');
    } else {
      // You is still open
      await button('Se déconnecter').tap();
    }
    // Back in the device's language
    await expect(button('Sign in')).toBeVisible();
  });

  if (platform !== 'web') {
    await test.step('The link asks to sign in first', async () => {
      await device.openLink('watchclub://settings/language');
      await expect(button('Sign in')).toBeVisible();
      await expect(screenTitle('Language')).not.toBeVisible();
    });
  }
});
