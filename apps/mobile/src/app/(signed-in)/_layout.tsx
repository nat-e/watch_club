import {useQuery} from '@tanstack/react-query';
import {unreadCountQuery} from '@watchclub/core/conversations/conversations';
import {useActiveScreen} from '@watchclub/core/playback-sessions/playback-session';
import {sharedUnseenCountQuery} from '@watchclub/core/playlists/playlists';
import {unseenCountQuery} from '@watchclub/core/requests/requests';
import {NativeTabs} from 'expo-router/native-tabs';
import {useMemo, useState} from 'react';
import {useTranslation} from 'react-i18next';
import {Platform} from 'react-native';
import {useCSSVariable} from 'uniwind';
import {ScreenBar} from '@/components/playback-sessions/screen-bar';
import {TabBarContext} from '@/tab-bar';

/** Whether the platform's tab bar holds the Screen bar itself, as iOS does since version 26 */
const HAS_TAB_BAR_ACCESSORY =
  Platform.OS === 'ios' && !Platform.isTV && Number(Platform.Version.split('.')[0]) >= 26;

/**
 * The screens of signed-in Users: the app's sections, as the platform's own tabs with its own
 * symbols, SF Symbols on iOS and Material Symbols on Android. Each section stacks its screens under
 * a header with their name. Playlists counts the Shared Unseen Playlists, Inbox the Conversations
 * with unread Messages, and You holds the pages that have no tab, such as My Requests, whose Unseen
 * Content Requests it counts. The Screen bar shows over the tabs while the Remote has a Screen to control. A screen can
 * hide the tab bar, and the Screen bar with it, with `useHiddenTabBar`.
 */
export default function SignedInLayout() {
  const {t} = useTranslation(['mobile', 'core']);
  const [card, foreground, mutedForeground, selected] = useCSSVariable([
    '--color-card',
    '--color-foreground',
    '--color-muted-foreground',
    '--color-selected',
  ]).map(value => String(value));
  const [isTabBarHidden, setIsTabBarHidden] = useState(false);
  const activeScreen = useActiveScreen();
  const hasScreenBar = activeScreen !== null && !isTabBarHidden;
  const hasDockedScreenBar = hasScreenBar && !HAS_TAB_BAR_ACCESSORY;
  const tabBar = useMemo(
    () => ({setIsHidden: setIsTabBarHidden, hasDockedScreenBar}),
    [hasDockedScreenBar],
  );
  const unseenCount = useQuery(unseenCountQuery).data?.count ?? 0;
  const unreadCount = useQuery(unreadCountQuery).data?.count ?? 0;
  const sharedUnseenCount = useQuery(sharedUnseenCountQuery).data?.count ?? 0;
  const labels = {
    home: t($ => $.core.home.title),
    browse: t($ => $.core.browse.title),
    playlists: t($ => $.core.playlists.title),
    inbox: t($ => $.core.inbox.title),
    you: t($ => $.mobile.you.title),
  };

  return (
    <TabBarContext value={tabBar}>
      <NativeTabs
        hidden={isTabBarHidden}
        backgroundColor={card}
        tintColor={foreground}
        iconColor={{default: mutedForeground, selected: foreground}}
        labelStyle={{default: {color: mutedForeground}, selected: {color: foreground}}}
        indicatorColor={selected}
        labelVisibilityMode="labeled"
      >
        {hasScreenBar && HAS_TAB_BAR_ACCESSORY && (
          <NativeTabs.BottomAccessory>
            <ScreenBar />
          </NativeTabs.BottomAccessory>
        )}
        <NativeTabs.Trigger name="(home)" accessibilityLabel={iosAccessibilityLabel(labels.home)}>
          <NativeTabs.Trigger.Icon sf={{default: 'house', selected: 'house.fill'}} md="home" />
          <NativeTabs.Trigger.Label>{labels.home}</NativeTabs.Trigger.Label>
        </NativeTabs.Trigger>
        <NativeTabs.Trigger
          name="(browse)"
          accessibilityLabel={iosAccessibilityLabel(labels.browse)}
        >
          <NativeTabs.Trigger.Icon
            sf={{default: 'movieclapper', selected: 'movieclapper.fill'}}
            md="movie"
          />
          <NativeTabs.Trigger.Label>{labels.browse}</NativeTabs.Trigger.Label>
        </NativeTabs.Trigger>
        <NativeTabs.Trigger
          name="(playlists)"
          accessibilityLabel={iosAccessibilityLabel(labels.playlists)}
        >
          <NativeTabs.Trigger.Icon sf="list.bullet" md="list" />
          <NativeTabs.Trigger.Label>{labels.playlists}</NativeTabs.Trigger.Label>
          {sharedUnseenCount > 0 && (
            <NativeTabs.Trigger.Badge>{String(sharedUnseenCount)}</NativeTabs.Trigger.Badge>
          )}
        </NativeTabs.Trigger>
        <NativeTabs.Trigger name="(inbox)" accessibilityLabel={iosAccessibilityLabel(labels.inbox)}>
          <NativeTabs.Trigger.Icon sf={{default: 'tray', selected: 'tray.fill'}} md="inbox" />
          <NativeTabs.Trigger.Label>{labels.inbox}</NativeTabs.Trigger.Label>
          {/* Rendered only with a count, as Android shows a badge that's `hidden` */}
          {unreadCount > 0 && (
            <NativeTabs.Trigger.Badge>{String(unreadCount)}</NativeTabs.Trigger.Badge>
          )}
        </NativeTabs.Trigger>
        <NativeTabs.Trigger name="(you)" accessibilityLabel={iosAccessibilityLabel(labels.you)}>
          <NativeTabs.Trigger.Icon
            sf={{default: 'person.crop.circle', selected: 'person.crop.circle.fill'}}
            md="account_circle"
          />
          <NativeTabs.Trigger.Label>{labels.you}</NativeTabs.Trigger.Label>
          {unseenCount > 0 && (
            <NativeTabs.Trigger.Badge>{String(unseenCount)}</NativeTabs.Trigger.Badge>
          )}
        </NativeTabs.Trigger>
      </NativeTabs>
    </TabBarContext>
  );
}

/**
 * Returns the label that VoiceOver reads for a tab on iOS, where a tab keeps reading the label of the
 * language the app started in. Android reads the tab's label itself, with its badge's count.
 */
function iosAccessibilityLabel(label: string): string | undefined {
  return Platform.OS === 'ios' ? label : undefined;
}
