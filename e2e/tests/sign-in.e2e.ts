import {expect} from 'e2e';
import {ADMIN} from '../api.ts';
import {test} from '../fixtures.ts';

test('signing in opens Home', async ({signedOut: _, signIn, screenTitle}) => {
  await signIn(ADMIN);

  await expect(screenTitle('Home')).toBeVisible();
});

test('a wrong password shows an error', async ({signedOut: _, button, fill, screen}) => {
  await fill('Username', ADMIN.username);
  await fill('Password', 'wrong password');
  await button('Sign in').tap();

  await expect(screen.getByText('Wrong username or password')).toBeVisible();
});
