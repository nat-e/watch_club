/**
 * The end-to-end tests' `test`: e2e's, with fixtures that start each test signed in or signed out,
 * and that reach the same controls on every target, however each platform shows them.
 */
import {test as base, expect, type Locator, type Screen} from 'e2e';
import {createUser, setUpMailServer, type TestUser, turnOffMailServer} from './api.ts';
import type config from './e2e.config.ts';
import {type FakeMailServer, startFakeMailServer} from './fake-mail-server.ts';
import {type FakeScreen, playOnFakeScreen, type ScreenPlay} from './fake-screen.ts';
import {WORKTREE} from './worktree.ts';

/**
 * The time a screen takes at most to load: the first one, which the development build loads from the
 * Expo dev server, and Home once signed in
 */
const SCREEN_LOAD_TIMEOUT = 30_000;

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
  /** The User of the test, created for it. */
  user: TestUser;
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
  /**
   * Opens the mobile app with an App Sign-In Link that has this token, as the web app's Get the app page
   * does. It signs in to the Instance that the app already talks to.
   */
  openAppSignInLink: (token: string) => Promise<void>;
  /** Opens a section of the app, such as Browse: a link of the main navigation on web, a tab on mobile. */
  openSection: (name: string) => Promise<void>;
  /** Opens the page of a Content of the Library, which it searches for from Browse, among its Content Type. */
  openContent: (content: SearchedContent) => Promise<void>;
  /**
   * Opens an item, such as Settings, of the menu of the User who's signed in: the test's, or the one
   * with this name. On web, it's the menu of their name, and on mobile, You, which their avatar opens.
   */
  openAccountItem: (name: string, username?: string) => Promise<void>;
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
  /** Closes the pop-up on top, such as the one of the Versions, with its Close button. */
  closePopup: () => Promise<void>;
  /** Returns a Version in the pop-up that Play opens, by its Definition, such as `720p`. */
  version: (definition: string, options?: {checked: boolean}) => Locator;
  /**
   * Plays a Version from the pop-up that Play opens: the one with this Definition, or else the one it
   * suggests.
   */
  playVersion: (definition?: string) => Promise<void>;
  /**
   * Shows the controls of the Player while its video plays. They hide a few seconds after the User last
   * touched the video, or moved the pointer over it.
   */
  showPlayerControls: () => Promise<void>;
  /**
   * Reports a problem with what plays, from the Player or the Remote: picks what's wrong, writes the
   * details, and sends it. The Player must show its controls.
   */
  reportProblem: (category: string, details: string) => Promise<void>;
  /** Plays on another Screen of the test's User, or of this one. Every Screen leaves as the test ends. */
  playOnScreen: (play: ScreenPlay, user?: TestUser) => Promise<FakeScreen>;
  /** Starts a Mail Server that the test stack sends its emails through, until the test ends. */
  startMailServer: () => Promise<FakeMailServer>;
  /** Opens the app signed in as the test's User, on Home. */
  signedIn: undefined;
  /** Opens the app signed out, on the sign-in screen. */
  signedOut: undefined;
}

/** e2e's `test`, with the fixtures that open WatchClub and reach its controls on every target. */
export const test = base.extend<AppFixtures, object, typeof config>({
  // biome-ignore lint/correctness/noEmptyPattern: e2e reads the fixtures it needs from the pattern
  user: async ({}, use) => {
    await use(await createUser());
  },

  // On Android, UI Automator sees a Compose button unnamed, beside the text of its label
  button: async ({platform, screen}, use) => {
    await use(label =>
      platform === 'android' ? screen.getByText(label) : screen.getByRole('button', label),
    );
  },

  fill: async ({device, platform, screen}, use) => {
    await use(async (label, value) => {
      if (platform === 'android') {
        // UI Automator sees a Compose field unnamed, beside its label, which focuses it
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

  openAppSignInLink: async ({device, platform}, use) => {
    await use(async token => {
      if (platform === 'web') {
        throw new Error('only the mobile app opens App Sign-In Links');
      }
      const instanceUrl = platform === 'android' ? androidMetroUrl() : WORKTREE.metroUrl;
      const params = new URLSearchParams({address: instanceUrl, token});
      await device.openLink(`watchclub://open?${params.toString()}`);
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
      // The web app searches from Browse's field, and the mobile app from a search bar it opens. Both
      // only search the Library before they get the title, as TMDB would answer from the internet
      if (platform === 'web') {
        const searchField = screen.getByRole('combobox', 'Search');
        await searchField.tap();
        await screen.getByRole('button', 'On WatchClub').tap();
        await searchField.fill(title);
        await searchField.press('Enter');
        // Browse has the same chips as the search page
        await screenTitle('Search').waitFor();
      } else {
        await screen.getByLabel('Search').tap();
        await screen.getByRole('checkbox', 'On WatchClub').tap();
        await screen.getByRole('textbox', 'Search').fill(title);
      }
      await screen.getByRole('radio', CONTENT_TYPE_CHIPS[contentType]).tap();
      const result = new RegExp(`^${title},? ${contentType}\\W+${year}`);
      await screen.getByRole(platform === 'web' ? 'link' : 'button', result).tap();
      await contentTitle(title).waitFor();
    });
  },

  openAccountItem: async ({button, platform, screen, user}, use) => {
    await use(async (name, username = user.username) => {
      if (platform === 'web') {
        await screen.getByRole('button', new RegExp(username)).tap();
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

  closePopup: async ({platform, screen}, use) => {
    await use(async () => {
      // Android shows it as an unnamed button, beside its label
      await (platform === 'android'
        ? screen.getByLabel('Close')
        : screen.getByRole('button', 'Close').last()
      ).tap();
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

  showPlayerControls: async ({browser, screen}, use) => {
    await use(async () => {
      if (browser !== undefined) {
        // Over the picture, from one point to another
        await browser.mouse.move(300, 200);
        await browser.mouse.move(310, 210);
      } else {
        // Waits until they hide: they could while the test reaches for one of them
        await screen.getByRole('button', 'Show the controls').tap();
      }
    });
  },

  // biome-ignore lint/correctness/noEmptyPattern: e2e reads the fixtures it needs from the pattern
  startMailServer: async ({}, use) => {
    // The whole test stack shares the setting, which a test whose clean-up failed leaves on
    await turnOffMailServer();

    let mailServer: FakeMailServer | undefined;
    await use(async () => {
      mailServer = await startFakeMailServer();
      await setUpMailServer(mailServer.port);
      return mailServer;
    });

    try {
      await turnOffMailServer();
    } finally {
      mailServer?.stop();
    }
  },

  reportProblem: async ({button, platform, screen}, use) => {
    await use(async (category, details) => {
      await screen.getByRole('button', 'Report a problem').tap();
      // UI Automator sees Compose's rows and fields unnamed
      const categoryRow =
        platform === 'android'
          ? screen.getByText(category)
          : screen.getByRole(platform === 'web' ? 'radio' : 'button', category);
      await categoryRow.tap();
      await screen.getByRole('textbox').fill(details);

      const send = button('Send report');
      await send.tap();
      // UI Automator doesn't see toasts
      if (platform !== 'android') {
        await expect(screen.getByText(/^Thanks!/)).toBeVisible();
      }
      await expect(send).not.toBeVisible();
    });
  },

  playOnScreen: async ({user}, use) => {
    const fakeScreens: FakeScreen[] = [];
    await use(async (play, screenUser = user) => {
      const fakeScreen = await playOnFakeScreen(screenUser, play);
      fakeScreens.push(fakeScreen);
      return fakeScreen;
    });
    for (const fakeScreen of fakeScreens) {
      fakeScreen.disconnect();
    }
  },

  signedIn: async ({signedOut: _, screenTitle, signIn, user}, use) => {
    await signIn(user);
    await expect(screenTitle('Home')).toBeVisible({timeout: SCREEN_LOAD_TIMEOUT});
    await use(undefined);
  },

  signedOut: async ({app, button, device, platform}, use) => {
    switch (platform) {
      // Each test starts in a new browser
      case 'web':
        await app.open('/');
        break;
      case 'ios':
        // The app keeps its session token in the keychain
        await device.clearKeychain();
        await app.clearState();
        // On the test stack's Expo dev server, from the target's launch arguments
        await app.open();
        break;
      // Its launcher doesn't read launch arguments, but opens the link that `expo run` opens. A link
      // to a running app reloads it after the test went on, and opens the dev menu: the link goes to a
      // cleared app instead
      case 'android':
        await app.clearState();
        await device.openLink(
          `exp+watchclub://?__expo_url=${encodeURIComponent(androidMetroUrl())}` +
            '&__expo_disable_onboarding=1&__expo_disable_auto_launch=1&__expo_disable_fab=1',
        );
        break;
    }
    await expect(button('Sign in')).toBeVisible({timeout: SCREEN_LOAD_TIMEOUT});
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
