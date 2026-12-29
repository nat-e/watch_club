/**
 * The end-to-end tests' `test`: e2e's, with fixtures that start each test signed in or signed out,
 * and that reach the same controls on every target, however each platform shows them.
 */
import {test as base, expect, type Locator, type Screen} from 'e2e';
import {ADMIN, removeAdminKindles, setUpMailServer, turnOffMailServer} from './api.ts';
import type config from './e2e.config.ts';
import {type FakeMailServer, startFakeMailServer} from './fake-mail-server.ts';
import {type FakeScreen, playOnFakeScreen, type ScreenPlay} from './fake-screen.ts';
import {WORKTREE} from './worktree.ts';

/** The time the development build takes at most to load the app from the Expo dev server */
const APP_LOAD_TIMEOUT = 30_000;

/** The name of the chip that picks each Content Type in search, by the Content Type's name */
const CONTENT_TYPE_CHIPS = {
  // biome-ignore-start lint/style/useNamingConvention: the names the app shows
  Movie: 'Movies',
  'TV show': 'TV shows',
  // biome-ignore-end lint/style/useNamingConvention: the names the app shows
};

/** A Content to search for, as its search result names it. */
export interface SearchedContent {
  title: string;
  /** Its Content Type's name */
  contentType: keyof typeof CONTENT_TYPE_CHIPS;
  /** The year it came out */
  year: number;
}

/** The fixtures of a test that opens the app. */
interface AppFixtures {
  /**
   * Opens the app: the web app's root, or the development build on the test stack's Expo dev server.
   * Web starts each test in a new browser, signed out. Android clears the app first, which signs it
   * out, and iOS opens it as the last test left it.
   */
  openApp: () => Promise<void>;
  /**
   * Returns the button that shows the label as its text, on every target. A button named only for
   * accessibility, such as an icon, is `screen.getByRole('button', name)` instead, or
   * `screen.getByLabel(name)` for one of the mobile app's top bar, as Android names its icon rather
   * than the button.
   */
  button: (label: string | RegExp) => Locator;
  /**
   * Fills the text field that shows the label, on every target. A field named only for
   * accessibility, such as the mobile app's search bar, is `screen.getByRole('textbox', name)`
   * instead.
   */
  fill: (label: string, value: string) => Promise<void>;
  /** Signs in on the sign-in screen with the credentials. */
  signIn: (credentials: {username: string; password: string}) => Promise<void>;
  /** Opens a section of the app, such as Browse: a link of the main navigation on web, a tab on mobile. */
  openSection: (name: string) => Promise<void>;
  /** Opens the page of a Content, which it searches for from Browse, among its Content Type. */
  openContent: (content: SearchedContent) => Promise<void>;
  /**
   * Opens an item of the signed-in User's own menu, such as Settings: on web, the menu of their name,
   * and on mobile, You, which their avatar opens.
   */
  openAccountItem: (name: string) => Promise<void>;
  /**
   * Returns the title of the screen that shows: the page's heading on web, and the navigation bar's
   * title on mobile. When opening a Content's page, use `contentTitle` instead: the screen before can
   * show the same title.
   */
  screenTitle: (title: string) => Locator;
  /**
   * Returns the title of a Content's page that just opened, even when the screen before it shows the
   * same title. On web and Android, it's the heading at the top of the page, which scrolls away with
   * it.
   */
  contentTitle: (title: string) => Locator;
  /**
   * Makes a poster show its action, such as its Play button. On mobile, the action must start hidden:
   * a first tap on the poster shows it, without opening the Content. On web, this returns at once, as
   * the poster shows its action under the pointer.
   */
  revealPosterAction: (poster: Locator, action: Locator) => Promise<void>;
  /** Returns a Version in the pop-up that Play opens, by its Definition, such as `720p`. */
  version: (definition: string, options?: {checked: boolean}) => Locator;
  /**
   * Plays a Version from the pop-up that Play opens: the one with this Definition, or else the one it
   * suggests.
   */
  playVersion: (definition?: string) => Promise<void>;
  /**
   * Plays an Episode on another Screen of the User, or of the one whose session's token it is. The Screen
   * leaves when the test ends.
   */
  playOnScreen: (play: ScreenPlay, token?: string) => Promise<FakeScreen>;
  /**
   * A Mail Server that the test stack sends its emails through until the test ends. The Instance
   * Administrator starts and ends without a Kindle.
   */
  mailServer: FakeMailServer;
  /** Opens the app signed in as the Instance Administrator, on Home. */
  signedIn: undefined;
  /** Opens the app signed out, on the sign-in screen. */
  signedOut: undefined;
}

/** e2e's `test`, with the fixtures that open WatchClub and reach its controls on every target. */
export const test = base.extend<AppFixtures, object, typeof config>({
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

  // On Android, UI Automator sees a Compose button or field unnamed, beside the text of its label: the
  // button is reached through its label's text, and the field focused by a tap on its label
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

  signIn: async ({button, fill}, use) => {
    await use(async ({username, password}) => {
      await fill('Username', username);
      await fill('Password', password);
      await button('Sign in').tap();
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

  openContent: async ({contentTitle, openSection, platform, screen, screenTitle}, use) => {
    await use(async ({title, contentType, year}) => {
      await openSection('Browse');
      // The web app searches from Browse's field, and the mobile app from a search bar it opens
      if (platform === 'web') {
        await screen.getByRole('combobox', 'Search').fill(title);
        await screen.getByRole('combobox', 'Search').press('Enter');
        // Browse has the same chips as the search page
        await screenTitle('Search').waitFor();
      } else {
        await screen.getByLabel('Search').tap();
        await screen.getByRole('textbox', 'Search').fill(title);
      }
      await screen.getByRole('radio', CONTENT_TYPE_CHIPS[contentType]).tap();
      const result = new RegExp(`^${title},? ${contentType}\\W+${year}`);
      await screen.getByRole(platform === 'web' ? 'link' : 'button', result).tap();
      await contentTitle(title).waitFor();
    });
  },

  openAccountItem: async ({button, platform, screen}, use) => {
    await use(async name => {
      if (platform === 'web') {
        await screen.getByRole('button', new RegExp(ADMIN.username)).tap();
        await screen.getByRole('menuitem', name).tap();
      } else {
        await screen.getByRole('button', 'You').tap();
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

  contentTitle: async ({platform, screen, screenTitle}, use) => {
    await use(title => {
      switch (platform) {
        // Home's Continue Watching shows the title too, as a level 2 heading
        case 'web':
          return screen.getByRole('heading', title, {level: 1});
        case 'ios':
          return screenTitle(title);
        // Other screens show the title too, such as in the search field, but not as a heading
        case 'android':
          return screen.getByRole('heading', title);
      }
    });
  },

  revealPosterAction: async ({platform}, use) => {
    await use(async (poster, action) => {
      if (platform === 'web') {
        return;
      }
      await poster.waitFor();
      await expect(action).not.toBeVisible();
      // In its corner, as the tab bar can cover its middle
      await poster.tap({position: {x: 16, y: 16}});
      // The app loads what the action is, such as Play, after the poster
      await action.waitFor();
    });
  },

  version: async ({screen}, use) => {
    await use((definition, options) =>
      screen.getByRole('radio', new RegExp(`^${definition}\\b`), options),
    );
  },

  playVersion: async ({button, screen, version}, use) => {
    await use(async definition => {
      await screen.getByRole('radio').first().waitFor();
      if (definition !== undefined) {
        await version(definition).tap();
        await version(definition, {checked: true}).waitFor();
      }
      await button(/^Play$/).tap();
    });
  },

  // biome-ignore lint/correctness/noEmptyPattern: e2e reads the fixtures it needs from the pattern
  playOnScreen: async ({}, use) => {
    let fakeScreen: FakeScreen | undefined;
    await use(async (play, token) => {
      fakeScreen = await playOnFakeScreen(play, token);
      return fakeScreen;
    });
    // The next tests' Play buttons would play on it
    fakeScreen?.disconnect();
  },

  // biome-ignore lint/correctness/noEmptyPattern: e2e reads the fixtures it needs from the pattern
  mailServer: async ({}, use) => {
    const mailServer = await startFakeMailServer();
    await setUpMailServer(mailServer.port);
    await removeAdminKindles();
    await use(mailServer);
    await removeAdminKindles();
    await turnOffMailServer();
    mailServer.stop();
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
 * notifications to a tab's name, such as "Inbox, 0 new notifications".
 */
function tab(screen: Screen, label: string): Locator {
  return screen.getByRole('tab', new RegExp(`^${label}\\b`));
}

/** Returns the test stack's Expo dev server as the Android Emulator reaches it, through its host. */
function androidMetroUrl(): string {
  const url = new URL(WORKTREE.metroUrl);
  url.hostname = '10.0.2.2';
  return url.toString();
}
