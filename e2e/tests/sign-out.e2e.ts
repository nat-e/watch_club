import {expect} from 'e2e';
import {test} from '../fixtures.ts';

test('signing out returns to the sign-in screen', async ({signedIn: _, screen}) => {
  await screen.getByRole('button', /admin/).tap();
  await screen.getByRole('menuitem', 'Sign out').tap();

  await expect(screen.getByRole('button', 'Sign in')).toBeVisible();
});
