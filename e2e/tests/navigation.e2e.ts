import {expect, type Screen} from 'e2e';
import {test} from '../fixtures.ts';

/** The sections of the mobile app, in the order of its tab bar */
const SECTIONS = ['Home', 'Browse', 'Playlists', 'Inbox', 'Requests'];

/** Returns the User's avatar, in the top bar of the mobile app. */
function avatar(screen: Screen) {
  return screen.getByRole('button', 'You');
}

test("the User's avatar opens You over the tabs, from the main screen of each", async ({
  signedIn: _,
  app,
  button,
  openSection,
  platform,
  screen,
  screenTitle,
}) => {
  if (platform === 'web') {
    test.skip("The web app's sidebar has the User's menu");
    return;
  }
  const tabs = screen.getByRole('tab');
  await expect(tabs).toHaveCount(SECTIONS.length);
  for (const section of SECTIONS) {
    await openSection(section);
    await expect(avatar(screen)).toBeVisible();
  }

  await openSection('Browse');
  await avatar(screen).tap();
  await expect(button('Sign out')).toBeVisible();
  await expect(tabs).toHaveCount(0);

  await app.back();
  await expect(screenTitle('Browse')).toBeVisible();
  await expect(tabs).toHaveCount(SECTIONS.length);
});

test("the User's avatar isn't on the screens that open inside a tab", async ({
  signedIn: _,
  openContent,
  platform,
  screen,
}) => {
  if (platform === 'web') {
    test.skip("The web app's sidebar has the User's menu");
    return;
  }
  await openContent({title: 'Big Buck Bunny', contentType: 'Movie', year: 2008});

  await expect(avatar(screen)).not.toBeVisible();
});

test('a link to a page of Settings opens it over the tabs', async ({
  signedIn: _,
  app,
  device,
  openSection,
  platform,
  screenTitle,
}) => {
  if (platform === 'web') {
    test.skip('A link to the mobile app');
    return;
  }
  await openSection('Browse');

  await device.openLink('watchclub://settings/language');
  await expect(screenTitle('Language')).toBeVisible();

  await app.back();
  await expect(screenTitle('Browse')).toBeVisible();
});

test('a link to a page of Settings asks to sign in first', async ({
  signedOut: _,
  button,
  device,
  platform,
  screenTitle,
}) => {
  if (platform === 'web') {
    test.skip('A link to the mobile app');
    return;
  }
  await device.openLink('watchclub://settings/language');

  await expect(button('Sign in')).toBeVisible();
  await expect(screenTitle('Language')).not.toBeVisible();
});
