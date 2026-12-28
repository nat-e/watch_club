import {afterEach, expect} from 'e2e';
import {setAdminAudioLanguage} from '../api.ts';
import {test} from '../fixtures.ts';

// The next tests sign in as the Instance Administrator too
afterEach(async () => {
  await setAdminAudioLanguage('original');
});

test('The Player starts on the track that was corrected to the language of the User', async ({
  signedIn: _,
  openAccountItem,
  platform,
  screen,
}) => {
  if (platform !== 'web') {
    test.skip('The mobile app has no Media Browser');
    return;
  }
  await setAdminAudioLanguage('fr');
  await openAccountItem('Media browser');
  await screen.getByRole('searchbox', 'Search media').fill('three audio tracks');
  await screen
    .getByText(/three audio tracks/)
    .first()
    .tap();

  // Uncorrected, the Player starts on another track, in English
  await screen.getByRole('button', 'Correct audio: unknown language').tap();
  const dialog = screen.getByRole('dialog', 'Correct audio');
  await dialog.getByRole('combobox', 'Language').tap();
  await screen.getByRole('combobox', 'Search languages').fill('French');
  await screen.getByRole('option', 'French').tap();
  await dialog.getByRole('button', 'Save').tap();
  await expect(screen.getByRole('button', 'Correct audio: French')).toBeVisible();

  await screen.getByRole('link', 'Play').tap();
  await screen.getByRole('button', 'Audio').tap();
  await expect(screen.getByRole('menuitemradio', /^French/, {checked: true})).toBeVisible();
});
