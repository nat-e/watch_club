import {expect} from 'e2e';
import {test} from '../fixtures.ts';

test('choosing French shows the app in French', async ({signedIn: _, screen}) => {
  await screen.getByRole('button', /admin/).tap();
  await screen.getByRole('menuitem', 'Settings').tap();
  await screen.getByRole('combobox', 'Language').tap();
  await screen.getByRole('option', 'French').tap();
  await screen.getByRole('button', 'Save').first().tap();

  await expect(screen.getByRole('heading', 'Paramètres')).toBeVisible();

  // Puts English back, for the next tests
  await screen.getByRole('combobox', 'Langue').tap();
  await screen.getByRole('option', 'Anglais (États-Unis)').tap();
  await screen.getByRole('button', 'Enregistrer').first().tap();
  await expect(screen.getByRole('heading', 'Settings')).toBeVisible();
});
