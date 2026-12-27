import {useCurrentUser} from '@watchclub/core/accounts/current-user';
import {router, Stack} from 'expo-router';
import type {ReactNode} from 'react';
import {useTranslation} from 'react-i18next';
import {Pressable} from 'react-native';
import {UserAvatar} from '@/components/accounts/user-avatar';

/**
 * The buttons on the right of the top bar of a tab's main screen: the screen's own, if any, then the
 * User's avatar, which opens You. Its children are `Stack.Toolbar.Button`s, not in a fragment or a
 * component of their own, as iOS only draws those it's given directly.
 */
export function TabToolbar({children}: {children?: ReactNode}) {
  const {t} = useTranslation('mobile');
  const user = useCurrentUser();

  return (
    <Stack.Toolbar placement="right">
      {children}
      {/* A view, as the toolbar's buttons only take symbols and images. Without the glass that iOS
          draws behind them */}
      <Stack.Toolbar.View hidesSharedBackground>
        {/* The size of the toolbar's buttons, and on Android their round ripple, over the avatar */}
        <Pressable
          accessibilityRole="button"
          accessibilityLabel={t($ => $.mobile.you.title)}
          onPress={() => {
            router.navigate('/you');
          }}
          android_ripple={{borderless: true, foreground: true, radius: 20}}
          className="items-center justify-center rounded-full ios:size-11 ios:active:opacity-70 android:size-12"
        >
          <UserAvatar user={user} />
        </Pressable>
      </Stack.Toolbar.View>
    </Stack.Toolbar>
  );
}
