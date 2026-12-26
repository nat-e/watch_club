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
import {AppState} from 'react-native';
import {GestureHandlerRootView} from 'react-native-gesture-handler';
import {useCSSVariable} from 'uniwind';
import {useChangesStream} from '@/changes';
import {Toaster} from '@/components/toaster';
import {Localization} from '@/l10n';
import {useIsPhone} from '@/screen-orientation';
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
 * The screens for where the User is: signing in, signed in, or unable to reach the Instance. On a
 * phone, they stay in portrait, but the Player and what opens over it, which turn with the phone.
 */
function Screens() {
  const {user, isInstanceUnreachable} = useSession();
  const isPhone = useIsPhone();
  useChangesStream();

  useEffect(() => {
    splashScreen.hide();
  }, []);

  return (
    <ThemeProvider value={useNavigationTheme()}>
      <Stack screenOptions={{headerShown: false, orientation: isPhone ? 'portrait_up' : undefined}}>
        <Stack.Protected guard={isInstanceUnreachable}>
          <Stack.Screen name="unreachable" />
        </Stack.Protected>
        <Stack.Protected guard={user === null && !isInstanceUnreachable}>
          <Stack.Screen name="sign-in" />
        </Stack.Protected>
        <Stack.Protected guard={user !== null}>
          <Stack.Screen name="(signed-in)" />
          <Stack.Screen name="watch/[mediaFileId]" options={{orientation: 'default'}} />
          {/* Not in the Browse tab, whose sheets iOS keeps over the Player and over Home */}
          <Stack.Screen name="episodes/[contentId]" options={SHEET_OPTIONS} />
          <Stack.Screen name="choose-version/[mediaId]" options={SHEET_OPTIONS} />
          <Stack.Screen name="choose-download/[mediaId]" options={SHEET_OPTIONS} />
          <Stack.Screen name="remote" options={SHEET_OPTIONS} />
          {/* Opens over the Player, which would otherwise turn to portrait behind it */}
          <Stack.Screen
            name="report-problem/[mediaFileId]"
            options={{...SHEET_OPTIONS, orientation: 'default'}}
          />
        </Stack.Protected>
      </Stack>
    </ThemeProvider>
  );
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
