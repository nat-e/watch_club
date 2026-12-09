import {expect} from 'e2e';
import {ADMIN, test} from '../fixtures.ts';

test('signing in opens Home', async ({signedOut: _, screen}) => {
  await screen.getByLabel('Username').fill(ADMIN.username);
  await screen.getByLabel('Password').fill(ADMIN.password);
  await screen.getByRole('button', 'Sign in').tap();

  await expect(screen.getByRole('heading', 'Home')).toBeVisible();
});

test('a wrong password shows an error', async ({signedOut: _, screen}) => {
  await screen.getByLabel('Username').fill(ADMIN.username);
  await screen.getByLabel('Password').fill('wrong password');
  await screen.getByRole('button', 'Sign in').tap();

  await expect(screen.getByText('Wrong username or password')).toBeVisible();
});
