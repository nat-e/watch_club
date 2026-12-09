/**
 * The end-to-end tests' `test`: e2e's, with fixtures that start each test signed in or signed out,
 * and that reach the same controls on every target, however each platform shows them.
 */
import {test as base, expect, type Locator, type Screen} from 'e2e';
import {developmentBuild} from './development-builds.ts';
import type config from './e2e.config.ts';
import {runScript, worktree} from './worktree.ts';

/** The Instance Administrator, whom the dev seed creates. */
export const ADMIN = {username: 'admin', password: 'passw0rd'};

/** The time the development build takes at most to load the app from the Expo dev server */
const APP_LOAD_TIMEOUT = 30_000;

/** The fixtures of a test that opens the app. */
interface AppFixtures {
  /**
   * Opens the app: the web app's root, or the development build on the test stack's Expo dev server.
   */
  openApp: () => Promise<void>;
  /**
   * Returns the button with the label. On Android, a Compose button is unnamed, and its label is a
   * text of its own, which the locator taps instead.
   */
  button: (label: string | RegExp) => Locator;
  /**
   * Fills the text field with the label. On Android, a Compose field is unnamed: this taps its label,
   * which focuses it, then fills the focused field.
   */
  fill: (label: string, value: string) => Promise<void>;
  /**
   * Signs in on the sign-in screen with the credentials, and waits for the screen that follows, after
   * turning down the offer to save the password that iOS makes.
   */
  signIn: (credentials: {username: string; password: string}) => Promise<void>;
  /** Opens a section of the app, such as Browse: a link of the main navigation on web, a tab on mobile. */
  openSection: (name: string) => Promise<void>;
  /**
   * Opens an item of the signed-in User's own menu, such as Settings: on web, the menu of their name,
   * and on mobile, the You tab.
   */
  openAccountItem: (name: string) => Promise<void>;
  /**
   * Returns the title of the screen that shows: the page's heading on web, and the navigation bar's
   * title on mobile.
   */
  screenTitle: (title: string) => Locator;
  /** Opens the app signed in as the Instance Administrator, on Home. */
  signedIn: undefined;
  /** Opens the app signed out, on the sign-in screen. */
  signedOut: undefined;
}

/** The fixtures that prepare a worker's device. */
interface DeviceFixtures {
  /** Installs the development build on the device, once per run: a no-op on web. */
  developmentBuild: undefined;
}

export const test = base.extend<AppFixtures, DeviceFixtures, typeof config>({
  developmentBuild: [
    // The device has booted when the fixture runs
    async ({platform}, use) => {
      if (platform === 'ios' || platform === 'android') {
        await runScript('scripts/e2e/devices.sh', [
          'install',
          worktree.device,
          developmentBuild(platform),
        ]);
      }
      await use(undefined);
    },
    {scope: 'worker', auto: true},
  ],

  openApp: async ({app, device, platform}, use) => {
    await use(async () => {
      switch (platform) {
        case 'web':
          await app.open('/');
          return;
        // From the target's launch arguments
        case 'ios':
          await app.open();
          return;
        // Its launcher doesn't read launch arguments, but opens the link that `expo run` opens. A
        // link to a running app reloads it after the test went on, and opens the dev menu: the link
        // goes to a cleared app instead, which also signs it out
        case 'android':
          await app.clearState();
          await device.openLink(
            `exp+watchclub://?__expo_url=${encodeURIComponent(androidMetroUrl())}` +
              '&__expo_disable_onboarding=1&__expo_disable_auto_launch=1&__expo_disable_fab=1',
          );
          return;
      }
    });
  },

  button: async ({platform, screen}, use) => {
    await use(label =>
      platform === 'android' ? screen.getByText(label) : screen.getByRole('button', label),
    );
  },

  fill: async ({device, platform, screen}, use) => {
    await use(async (label, value) => {
      if (platform === 'android') {
        await screen.getByText(label).tap();
        await device.locator('role=text-field focused').fill(value);
      } else {
        await screen.getByRole('textbox', label).fill(value);
      }
    });
  },

  signIn: async ({button, fill, screen}, use) => {
    await use(async ({username, password}) => {
      const signInButton = button('Sign in');
      await fill('Username', username);
      await fill('Password', password);
      await signInButton.tap();

      const notNow = screen.getByRole('button', 'Not Now');
      await expect(signInButton).toBeHidden();
      if (await notNow.isVisible()) {
        await notNow.tap();
      }
    });
  },

  openSection: async ({platform, screen}, use) => {
    await use(async name => {
      if (platform === 'web') {
        await screen.getByRole('navigation').getByRole('link', name).tap();
      } else {
        await tab(screen, name).tap();
      }
    });
  },

  openAccountItem: async ({button, platform, screen}, use) => {
    await use(async name => {
      if (platform === 'web') {
        await screen.getByRole('button', new RegExp(ADMIN.username)).tap();
        await screen.getByRole('menuitem', name).tap();
      } else {
        await tab(screen, 'You').tap();
        await button(name).tap();
      }
    });
  },

  screenTitle: async ({platform, screen}, use) => {
    await use(title => {
      switch (platform) {
        case 'web':
          return screen.getByRole('heading', title);
        case 'ios':
          return screen.getByRole('navigation').getByText(title);
        // Android's toolbar has no role, but comes before the tab bar, whose labels can be the same
        case 'android':
          return screen.getByText(title).first();
      }
    });
  },

  signedIn: async ({button, openApp, signIn, screenTitle}, use) => {
    await openApp();
    const signInButton = button('Sign in');
    const home = screenTitle('Home');
    await expect(signInButton.or(home)).toBeVisible({timeout: APP_LOAD_TIMEOUT});
    if (await signInButton.isVisible()) {
      await signIn(ADMIN);
    }
    await expect(home).toBeVisible();
    await use(undefined);
  },

  signedOut: async ({app, button, device, platform, openApp}, use) => {
    // The app keeps its session token in secure storage, which is the keychain on iOS. Android's
    // `openApp` clears the app
    if (platform === 'ios') {
      await device.clearKeychain();
      await app.clearState();
    }
    await openApp();
    await expect(button('Sign in')).toBeVisible({timeout: APP_LOAD_TIMEOUT});
    await use(undefined);
  },
});

/**
 * Returns the tab of the mobile app's tab bar with the label. Android adds the count of new
 * notifications to a tab's name, such as "You, 0 new notifications".
 */
function tab(screen: Screen, label: string): Locator {
  return screen.getByRole('tab', new RegExp(`^${label}\\b`));
}

/** Returns the test stack's Expo dev server as the Android Emulator reaches it, through its host. */
function androidMetroUrl(): string {
  const url = new URL(worktree.metroUrl);
  url.hostname = '10.0.2.2';
  return url.toString();
}
