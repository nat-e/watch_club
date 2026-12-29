import {expect} from 'e2e';
import {ADMIN, createAppSignInLink} from '../api.ts';
import {test} from '../fixtures.ts';

test('Get the app shows the QR code that a phone scans', async ({
  signedIn: _,
  openAccountItem,
  platform,
  screen,
}) => {
  if (platform !== 'web') {
    test.skip('The mobile app is already there');
    return;
  }

  await openAccountItem('Get the app');

  await expect(
    screen.getByRole('img', 'QR code to install WatchClub and sign in on your phone or tablet'),
  ).toBeVisible();
});

test('an App Sign-In Link signs in once the User agrees, and only once', async ({
  signedOut: _,
  button,
  openAccountItem,
  openAppSignInLink,
  platform,
  screen,
  screenTitle,
}) => {
  if (platform === 'web') {
    test.skip('Only the mobile app opens these links');
    return;
  }
  const token = await createAppSignInLink(ADMIN);

  await openAppSignInLink(token);
  await expect(screen.getByText('Sign in to WatchClub?')).toBeVisible();
  // iOS reads a detail as one element, with its label
  await expect(
    screen.getByText(ADMIN.username).or(screen.getByLabel(`Username, ${ADMIN.username}`)),
  ).toBeVisible();
  await button('Sign in').tap();
  await expect(screenTitle('Home')).toBeVisible();

  await openAccountItem('Sign out');
  await expect(button('Sign in')).toBeVisible();
  await openAppSignInLink(token);
  await expect(screen.getByText('This link no longer works')).toBeVisible();
});
