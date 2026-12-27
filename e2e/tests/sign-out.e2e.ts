import {expect} from 'e2e';
import {test} from '../fixtures.ts';

test('signing out returns to the sign-in screen', async ({
  signedIn: _,
  button,
  openAccountItem,
}) => {
  await openAccountItem('Sign out');

  await expect(button('Sign in')).toBeVisible();
});
