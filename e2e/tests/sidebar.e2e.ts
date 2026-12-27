import {expect} from 'e2e';
import {test} from '../fixtures.ts';

test("the window's width decides how the sidebar shows", async ({
  signedIn: _,
  browser,
  openSection,
  screen,
  screenTitle,
}) => {
  if (browser === undefined) {
    test.skip('The mobile app has tabs instead of a sidebar');
    return;
  }
  const navigation = screen.getByRole('navigation', 'Main navigation');
  const navigationWidth = async () => (await navigation.boundingBox())?.width;
  const menuButton = screen.getByRole('button', 'Show or hide the sidebar');

  // The narrowest window with the full sidebar
  await browser.setViewport({width: 1024, height: 800});
  await expect(menuButton).not.toBeVisible();
  await expect.poll(navigationWidth).toBeGreaterThan(200);

  // The widest window with the strip, whose icons keep their names
  await browser.setViewport({width: 1023, height: 800});
  await expect(menuButton).not.toBeVisible();
  await expect.poll(navigationWidth).toBeLessThan(50);
  await openSection('Browse');
  await expect(screenTitle('Browse')).toBeVisible();

  // The widest window that hides it
  await browser.setViewport({width: 767, height: 800});
  await expect(navigation).not.toBeVisible();
  await menuButton.tap();
  await expect(navigation).toBeVisible();
  // The names it shows need no tooltips, which would take the Escape
  const firstLink = screen.getByRole('link', 'WatchClub');
  await expect(firstLink).toBeFocused();
  await firstLink.press('Escape');
  await expect(navigation).not.toBeVisible();

  // A menu left open doesn't open by itself once the window is narrow again
  await menuButton.tap();
  await expect(navigation).toBeVisible();
  await browser.setViewport({width: 1023, height: 800});
  await expect.poll(navigationWidth).toBeLessThan(50);
  await browser.setViewport({width: 767, height: 800});
  await expect(menuButton).toBeVisible();
  await expect(navigation).not.toBeVisible();
});
