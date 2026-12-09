/**
 * The end-to-end tests' `test`: e2e's, with fixtures that start each test signed in or signed out, on
 * every target.
 */
import {test as base, expect, type Locator} from 'e2e';
import {developmentBuild} from './development-builds.ts';
import type config from './e2e.config.ts';
import {worktree} from './worktree.ts';

/** The Instance Administrator, whom the dev seed creates. */
export const ADMIN = {username: 'admin', password: 'passw0rd'};

/** The fixtures of a test that opens the app. */
interface AppFixtures {
  /**
   * Opens the app: the web app's root, or the development build on the test stack's Expo dev server.
   */
  openApp: () => Promise<void>;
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
    async ({device, platform}, use) => {
      if (platform === 'ios' || platform === 'android') {
        await device.installApp(developmentBuild(platform));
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
        // Its launcher doesn't read launch arguments
        case 'android':
          await app.open();
          await device.openLink(
            `exp+watchclub://expo-development-client/?url=${encodeURIComponent(androidMetroUrl())}`,
          );
          return;
      }
    });
  },

  openSection: async ({platform, screen}, use) => {
    await use(async name => {
      if (platform === 'web') {
        await screen.getByRole('navigation').getByRole('link', name).tap();
      } else {
        await screen.getByRole('tab', name).tap();
      }
    });
  },

  openAccountItem: async ({platform, screen}, use) => {
    await use(async name => {
      if (platform === 'web') {
        await screen.getByRole('button', new RegExp(ADMIN.username)).tap();
        await screen.getByRole('menuitem', name).tap();
      } else {
        await screen.getByRole('tab', 'You').tap();
        await screen.getByRole('button', name).tap();
      }
    });
  },

  screenTitle: async ({platform, screen}, use) => {
    await use(title =>
      platform === 'web'
        ? screen.getByRole('heading', title)
        : screen.getByRole('navigation').getByText(title),
    );
  },

  signIn: async ({screen}, use) => {
    await use(async ({username, password}) => {
      const signInButton = screen.getByRole('button', 'Sign in');
      await screen.getByRole('textbox', 'Username').fill(username);
      await screen.getByRole('textbox', 'Password').fill(password);
      await signInButton.tap();

      const notNow = screen.getByRole('button', 'Not Now');
      await expect(signInButton).toBeHidden();
      if (await notNow.isVisible()) {
        await notNow.tap();
      }
    });
  },

  signedIn: async ({openApp, signIn, screen, screenTitle}, use) => {
    await openApp();
    const signInButton = screen.getByRole('button', 'Sign in');
    const home = screenTitle('Home');
    await expect(signInButton.or(home)).toBeVisible();
    if (await signInButton.isVisible()) {
      await signIn(ADMIN);
    }
    await expect(home).toBeVisible();
    await use(undefined);
  },

  signedOut: async ({app, device, platform, openApp, screen}, use) => {
    // The app keeps its session token in secure storage, which is the keychain on iOS
    if (platform === 'ios') {
      await device.clearKeychain();
    }
    if (platform === 'ios' || platform === 'android') {
      await app.clearState();
    }
    await openApp();
    await expect(screen.getByRole('button', 'Sign in')).toBeVisible();
    await use(undefined);
  },
});

/** Returns the test stack's Expo dev server as the Android Emulator reaches it, through its host. */
function androidMetroUrl(): string {
  const url = new URL(worktree.metroUrl);
  url.hostname = '10.0.2.2';
  return url.toString();
}
