import {expect} from 'e2e';
import {ADMIN} from '../api.ts';
import {test} from '../fixtures.ts';

test('signing in opens Home', async ({signedOut: _, signIn, screenTitle}) => {
  await signIn(ADMIN);

  await expect(screenTitle('Home')).toBeVisible();
});

test('a wrong password shows an error', async ({signedOut: _, signIn, screen}) => {
  await signIn({...ADMIN, password: 'wrong password'});

  await expect(screen.getByText('Wrong username or password')).toBeVisible();
});
