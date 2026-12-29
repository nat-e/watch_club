import {expect} from 'e2e';
import {createAppSignInLink} from '../api.ts';
import {test} from '../fixtures.ts';

/** The sections of the mobile app, in the order of its tab bar */
const SECTIONS = ['Home', 'Browse', 'Playlists', 'Inbox', 'Requests'];

test('A User signs in, changes their language, then signs out', async ({
  signedOut: _,
  app,
  button,
  closePopup,
  device,
  openAccountItem,
  openAppSignInLink,
  openSection,
  platform,
  screen,
  screenTitle,
  signIn,
  user,
}) => {
  const avatar = screen.getByRole('button', 'You');
  const tabs = screen.getByRole('tab');
  /** Checks that the tabs show, on this section's. */
  const expectOpenTab = async (section: string) => {
    await expect(tabs).toHaveCount(SECTIONS.length);
    // Android adds the count of new notifications to a tab's name
    await expect(screen.getByRole('tab', new RegExp(`^${section}\\b`))).toBeSelected();
  };

  await test.step('A wrong password shows an error', async () => {
    await signIn({...user, password: 'wrong password'});
    await expect(screen.getByText('Wrong username or password')).toBeVisible();
  });

  await test.step('Signing in opens Home', async () => {
    await signIn(user);
    await expect(screenTitle('Home')).toBeVisible({timeout: 30_000});
  });

  if (platform === 'web') {
    await test.step('Get the app shows the QR code that a phone scans', async () => {
      await openAccountItem('Get the app');
      await expect(
        screen.getByRole('img', 'QR code to install WatchClub and sign in on your phone or tablet'),
      ).toBeVisible();
      await closePopup();
    });
  } else {
    await test.step('The avatar of each tab opens You over the tabs', async () => {
      for (const section of SECTIONS) {
        await openSection(section);
        await avatar.tap();
        await expect(button('Sign out')).toBeVisible();
        await expect(tabs).toHaveCount(0);
        await app.back();
        await expectOpenTab(section);
      }
    });

    await test.step('A link opens a page of Settings over the tabs', async () => {
      await device.openLink('watchclub://settings/language');
      await expect(screenTitle('Language')).toBeVisible();
      await expect(tabs).toHaveCount(0);
      await app.back();
      await expectOpenTab('Requests');
    });
  }

  await test.step('Choosing French shows the app in French', async () => {
    await openAccountItem('Settings');
    // A field to save on web, and a screen that saves the choice on mobile
    if (platform === 'web') {
      await screen.getByRole('combobox', 'Language').tap();
      await screen.getByRole('option', 'French').tap();
      await button('Save').first().tap();
    } else {
      await button(/^Language\b/).tap();
      await button('French').tap();
      // Saving goes back to Settings. The screens below were already open in English
      await expect(screenTitle('Paramètres')).toBeVisible();
      // The toast covers the back button on iOS
      await expect(screen.getByText('Ta langue est enregistrée').first()).not.toBeVisible();
      await app.back();
      await expect(screenTitle('Moi')).toBeVisible();
      await app.back();
    }
    await openSection('Accueil');
    await expect(screenTitle('Accueil')).toBeVisible();
  });

  await test.step('Signing out returns to the sign-in screen', async () => {
    if (platform === 'web') {
      await openAccountItem('Se déconnecter');
    } else {
      const frenchAvatar = screen.getByRole('button', 'Moi');
      const signOut = button('Se déconnecter');
      if (platform === 'android') {
        // The toast of the saved language covers the avatar for 4 seconds and takes the taps, but UI
        // Automator doesn't see toasts: the test can't wait until it leaves
        await expect(async () => {
          // You can still be opening from the last tap, over the avatar
          if (await frenchAvatar.isVisible()) {
            await frenchAvatar.tap({timeout: 2_000});
          }
          await expect(signOut).toBeVisible({timeout: 5_000});
        }).toPass({timeout: 30_000});
      } else {
        await frenchAvatar.tap();
      }
      await signOut.tap();
    }
    // Back in the device's language
    await expect(button('Sign in')).toBeVisible();
  });

  if (platform !== 'web') {
    await test.step('The link asks to sign in first', async () => {
      await device.openLink('watchclub://settings/language');
      // The link can open the sign-in screen again, which shows two buttons while it slides in
      await expect(button('Sign in')).toHaveCount(1);
      await expect(screenTitle('Language')).not.toBeVisible();
    });

    await test.step('An App Sign-In Link signs in once the User agrees', async () => {
      await openAppSignInLink(await createAppSignInLink(user));
      await expect(screen.getByText('Sign in to WatchClub?')).toBeVisible();
      // iOS reads a detail as one element, with its label
      await expect(
        screen.getByText(user.username).or(screen.getByLabel(`Username, ${user.username}`)),
      ).toBeVisible();
      // The sign-in screen's button is still there while this screen slides in
      await expect(button('Sign in')).toHaveCount(1);
      await button('Sign in').tap();
      // In the User's language
      await expect(screenTitle('Accueil')).toBeVisible();
    });
  }
});
