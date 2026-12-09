import {expect} from 'e2e';
import {ADMIN, test} from '../fixtures.ts';

test('signing in opens Home', async ({signedOut: _, signIn, screenTitle}) => {
  await signIn(ADMIN);

  await expect(screenTitle('Home')).toBeVisible();
});

test('a wrong password shows an error', async ({signedOut: _, screen}) => {
  await screen.getByRole('textbox', 'Username').fill(ADMIN.username);
  await screen.getByRole('textbox', 'Password').fill('wrong password');
  await screen.getByRole('button', 'Sign in').tap();

  await expect(screen.getByText('Wrong username or password')).toBeVisible();
});
