import {Stack} from 'expo-router';
import {type ReactNode, use} from 'react';
import {Platform, View} from 'react-native';
import {useSafeAreaInsets} from 'react-native-safe-area-context';
import {TvBar} from '@/components/playback-sessions/tv-bar';
import {TabBarContext} from '@/tab-bar';

/**
 * The stack of a tab's screens, whose children are its `Stack.Screen`s, over the TV bar when the tab
 * docks it.
 */
export function TabStack({children}: {children: ReactNode}) {
  const {hasDockedTvBar} = use(TabBarContext);
  const insets = useSafeAreaInsets();
  // iOS draws the tab bar over the tab, while Android's tab ends above it
  const tabBarHeight = Platform.OS === 'ios' ? insets.bottom : 0;

  return (
    <View className="flex-1">
      <View className="flex-1">
        <Stack>{children}</Stack>
      </View>
      {hasDockedTvBar && (
        <View
          className="border-t border-border-subtle bg-popover"
          style={{paddingBottom: tabBarHeight}}
        >
          <TvBar />
        </View>
      )}
    </View>
  );
}
