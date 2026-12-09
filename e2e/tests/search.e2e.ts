import {expect} from 'e2e';
import {test} from '../fixtures.ts';

test('searching finds a Movie, which opens its page', async ({signedIn: _, screen}) => {
  await screen.getByRole('link', 'Browse').tap();
  await screen.getByRole('combobox', 'Search').fill('Big Buck Bunny');
  await screen.getByRole('combobox', 'Search').press('Enter');
  await screen.getByRole('link', /^Big Buck Bunny Movie 2008/).tap();

  await expect(screen.getByRole('heading', 'Big Buck Bunny')).toBeVisible();
});
