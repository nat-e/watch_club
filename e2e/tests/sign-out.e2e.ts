import {expect} from 'e2e';
import {test} from '../fixtures.ts';

test('signing out returns to the sign-in screen', async ({
  signedIn: _,
  openAccountItem,
  screen,
}) => {
  await openAccountItem('Sign out');

  await expect(screen.getByRole('button', 'Sign in')).toBeVisible();
});
