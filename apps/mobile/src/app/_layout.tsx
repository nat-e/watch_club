import '../global.css';
import * as sentry from '@sentry/react-native';
import {focusManager, QueryClientProvider} from '@tanstack/react-query';
import {hideRevealedPoster} from '@watchclub/core/contents/poster-reveal';
import {createQueryClient} from '@watchclub/core/query-client';
import {
  DarkTheme,
  type NativeStackNavigationOptions,
  Stack,
  type Theme,
  ThemeProvider,
} from 'expo-router';
import * as splashScreen from 'expo-splash-screen';
import {StatusBar} from 'expo-status-bar';
import {useEffect, useMemo} from 'react';
import {AppState, Dimensions, Platform, useWindowDimensions} from 'react-native';
import {GestureHandlerRootView} from 'react-native-gesture-handler';
import {useCSSVariable} from 'uniwind';
import {useChangesStream} from '@/changes';
import {Toaster} from '@/components/toaster';
import {Localization} from '@/l10n';
import {routeNameBelow} from '@/navigation';
import {reportToInstance, startSentry} from '@/sentry';
import {SessionProvider, useSession} from '@/session';
import {SessionStore} from '@/session-store';

void startSentry();
void splashScreen.preventAutoHideAsync();

const queryClient = createQueryClient();
const sessionStore = new SessionStore(queryClient);
// Sentry reports to the Session's Instance, which changes when the User signs in to another one
sessionStore.subscribe(() => {
  void reportToInstance(sessionStore.getSession()?.instanceUrl ?? null);
});
void sessionStore.restore();

// TanStack Query asks the API again when the app comes back to the foreground, as for a browser tab
focusManager.setEventListener(setFocused => {
  const subscription = AppState.addEventListener('change', state => {
    setFocused(state === 'active');
  });
  return () => {
    subscription.remove();
  };
});

/** The options of the screens that open as a sheet, under a header that they title. */
const SHEET_OPTIONS: NativeStackNavigationOptions = {
  headerShown: true,
  title: '',
  presentation: 'modal',
};

/** The shortest side of the smallest tablets, in points, as Android tells them from phones */
const MIN_TABLET_SIDE = 600;

export default sentry.wrap(RootLayout);

function RootLayout() {
  return (
    // Gesture Handler's root lets the User swipe toasts away. Any touch hides the poster that a tap
    // revealed, but one on that poster
    <GestureHandlerRootView style={{flex: 1}} onTouchStart={hideRevealedPoster}>
      <QueryClientProvider client={queryClient}>
        <SessionProvider store={sessionStore}>
          <Localization>
            <StatusBar style="light" />
            <Screens />
            <Toaster />
          </Localization>
        </SessionProvider>
      </QueryClientProvider>
    </GestureHandlerRootView>
  );
}

/**
 * The screens for where the User is: signing in, signed in, or unable to reach the Instance, and the one
 * that an App Sign-In Link opens. On a phone, they stay in portrait, but the Player and Report a problem
 * over it, which turn with it.
 */
function Screens() {
  const {user, isInstanceUnreachable} = useSession();
  // The screen to go to from one that isn't for where the User is. Else Expo Router picks one itself, which
  // can be the one that a link opens
  const signInOrHome = user === null ? '/sign-in' : '/';
  const start = isInstanceUnreachable ? '/unreachable' : signInOrHome;
  const isPhone = useIsPhone();
  // Undefined on an iPad, where 'default' leaves out upside down. Android keeps the last orientation
  // it was given, so a phone that unfolds needs 'default' to turn again
  const turningOrientation = Platform.OS === 'ios' && !isPhone ? undefined : 'default';
  const orientation = isPhone ? 'portrait_up' : turningOrientation;
  useChangesStream();

  useEffect(() => {
    splashScreen.hide();
  }, []);

  return (
    <ThemeProvider value={useNavigationTheme()}>
      <Stack screenOptions={{headerShown: false, orientation}}>
        <Stack.Protected guard={isInstanceUnreachable} redirectTo={start}>
          <Stack.Screen name="unreachable" />
        </Stack.Protected>
        <Stack.Protected guard={user === null && !isInstanceUnreachable} redirectTo={start}>
          <Stack.Screen name="sign-in" />
        </Stack.Protected>
        <Stack.Protected guard={user !== null} redirectTo={start}>
          <Stack.Screen name="(signed-in)" />
          <Stack.Screen
            name="watch/[mediaFileId]"
            // Hides Android's navigation buttons, which a swipe from the edge shows for a moment
            options={{orientation: turningOrientation, navigationBarHidden: true}}
          />
          {/* Not in the Browse tab, whose sheets iOS keeps over the Player and over Home */}
          <Stack.Screen name="episodes/[contentId]" options={SHEET_OPTIONS} />
          <Stack.Screen name="choose-version/[mediaId]" options={SHEET_OPTIONS} />
          <Stack.Screen name="choose-download/[mediaId]" options={SHEET_OPTIONS} />
          <Stack.Screen name="read-book/[mediaId]" options={SHEET_OPTIONS} />
          <Stack.Screen name="remote" options={SHEET_OPTIONS} />
          {/* Over the Player, which would otherwise turn to portrait behind it, or over the Remote */}
          <Stack.Screen
            name="report-problem/[mediaFileId]"
            options={({navigation, route}) => ({
              ...SHEET_OPTIONS,
              orientation:
                routeNameBelow(navigation.getState(), route) === 'watch/[mediaFileId]'
                  ? turningOrientation
                  : orientation,
            })}
          />
        </Stack.Protected>
        {/* An App Sign-In Link opens it wherever the User is */}
        <Stack.Screen name="open" />
      </Stack>
    </ThemeProvider>
  );
}

/** Returns whether the app runs on a phone, which a foldable is until it's unfolded. */
function useIsPhone(): boolean {
  // Draws again when the screen changes, such as when a phone unfolds. The window itself can be
  // smaller than the screen, on a tablet that shows two apps
  useWindowDimensions();
  const {width, height} = Dimensions.get('screen');
  return !Platform.isTV && Math.min(width, height) < MIN_TABLET_SIDE;
}

/** Returns the app's colors as a theme for the navigators' headers and screens. */
function useNavigationTheme(): Theme {
  const [background, card, foreground, border, destructive] = useCSSVariable([
    '--color-background',
    '--color-card',
    '--color-foreground',
    '--color-border',
    '--color-destructive',
  ]);
  return useMemo(
    () => ({
      ...DarkTheme,
      colors: {
        // Back buttons take the text's color rather than a brand color
        primary: String(foreground),
        background: String(background),
        card: String(card),
        text: String(foreground),
        border: String(border),
        notification: String(destructive),
      },
    }),
    [background, card, foreground, border, destructive],
  );
}
