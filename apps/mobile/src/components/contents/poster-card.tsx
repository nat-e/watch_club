import type {ExternalContentId, Image} from '@watchclub/api';
import type {PosterDetails} from '@watchclub/core/contents/content';
import {hideRevealedPoster, usePosterReveal} from '@watchclub/core/contents/poster-reveal';
import type {PosterRecommenders} from '@watchclub/core/conversations/words';
import type {WatchBadge} from '@watchclub/core/watch-progress/watch-progress';
import {useFocusEffect} from 'expo-router';
import {type ReactNode, useCallback, useRef, useState} from 'react';
import {useTranslation} from 'react-i18next';
import {Platform, Pressable, Text, View} from 'react-native';
import Animated from 'react-native-reanimated';
import {UserAvatars} from '@/components/accounts/user-avatar';
import {openContentScreen} from '@/components/contents/content-screen';
import {Poster} from '@/components/contents/poster';
import {WatchBadgeSymbol} from '@/components/contents/watch-badge-symbol';
import {NewBadge} from '@/components/new-badge';
import {useIsScreenReaderOn} from '@/screen-reader';

/** The time the title and the action take to fade in or out */
const FADE_MS = 200;

/** The farthest a finger moves during a tap, in points, as iOS tells it from a scroll */
const MAX_TAP_MOVE = 10;

/** A Content as a poster card shows it. */
interface PosterCardContent extends ExternalContentId {
  title: string;
  poster: Image | null;
}

/**
 * A Content's poster that opens its screen, `width` points wide, as the web app's poster card. The
 * first tap shows its title over a shade, with its `details` when given and its `action`, such as
 * its Play or Request button, and the next one opens the Content or does the action. A tap
 * elsewhere, a scroll or another screen hides them.
 *
 * They also show while a TV's remote is on the poster or its action, and always with a screen reader,
 * which reaches both.
 */
export function PosterCard({
  content,
  width,
  details,
  action,
  watchBadge = null,
  recommenders = null,
  isNew = false,
}: {
  content: PosterCardContent;
  width: number;
  details?: PosterDetails;
  action: ReactNode;
  watchBadge?: WatchBadge | null;
  recommenders?: PosterRecommenders | null;
  /** Whether it's ringed, with a New badge */
  isNew?: boolean;
}) {
  const {t} = useTranslation('core');
  const {isRevealed, reveal} = usePosterReveal();
  const isScreenReaderOn = useIsScreenReaderOn();
  const [focused, setFocused] = useState<'poster' | 'action' | null>(null);
  const touchStart = useRef({pageX: 0, pageY: 0});
  const isShown = isRevealed || isScreenReaderOn || focused !== null;
  const fade = {
    opacity: isShown ? 1 : 0,
    transitionProperty: 'opacity',
    transitionDuration: FADE_MS,
  } as const;

  // Leaving the screen, such as for the Content's or the Player's, hides it for when they come back
  useFocusEffect(useCallback(() => (isRevealed ? hideRevealedPoster : undefined), [isRevealed]));

  const spokenDetails = [recommenders?.label, watchBadge?.label].filter(
    label => label !== undefined,
  );
  return (
    <View
      style={{width}}
      onTouchStart={event => {
        touchStart.current = event.nativeEvent;
        // The app's root hides the revealed poster on any other touch
        if (isRevealed) {
          event.stopPropagation();
        }
      }}
      // The touch became a scroll: iOS goes on sending its moves, and Android cancels it
      onTouchMove={event => {
        const {pageX, pageY} = event.nativeEvent;
        const start = touchStart.current;
        if (Math.hypot(pageX - start.pageX, pageY - start.pageY) > MAX_TAP_MOVE) {
          hideRevealedPoster();
        }
      }}
      onTouchCancel={hideRevealedPoster}
      onBlur={() => {
        setFocused(null);
      }}
    >
      <Poster
        image={content.poster}
        width={width}
        placeholderSymbol={{ios: 'photo', android: 'image'}}
      />
      {recommenders && (
        <View pointerEvents="none" className="absolute top-1.5 left-1.5">
          <UserAvatars users={recommenders.users} />
        </View>
      )}
      <View
        pointerEvents="none"
        accessibilityElementsHidden
        importantForAccessibility="no-hide-descendants"
        className="absolute top-1.5 right-1.5 items-end gap-tight"
      >
        {isNew && <NewBadge>{t($ => $.core.myRequests.new)}</NewBadge>}
        {watchBadge && (
          <View className="size-6 items-center justify-center rounded-full bg-black/80">
            <WatchBadgeSymbol isWatched={watchBadge.isWatched} size={14} />
          </View>
        )}
      </View>
      <Animated.View
        pointerEvents="none"
        accessibilityElementsHidden
        importantForAccessibility="no-hide-descendants"
        className="absolute inset-0"
        style={fade}
      >
        <View className="flex-1 justify-end gap-1 overflow-hidden rounded-lg bg-linear-to-t from-black/90 via-black/60 to-transparent p-related">
          {/* Two lines, which end under the action on a phone's posters */}
          <Text numberOfLines={2} className="text-xs font-semibold text-white">
            {content.title}
          </Text>
          {details && <DetailsLine details={details} />}
        </View>
      </Animated.View>

      <Pressable
        accessibilityRole="button"
        accessibilityLabel={
          isNew ? t($ => $.core.myRequests.newRequestLabel, {title: content.title}) : content.title
        }
        accessibilityValue={spokenDetails.length > 0 ? {text: spokenDetails.join(', ')} : undefined}
        onPress={() => {
          openContentScreen(content);
        }}
        onFocus={() => {
          setFocused('poster');
        }}
        // A TV's remote only goes down to what ends lower: the action, in the middle of the poster
        className={`absolute inset-x-0 top-0 rounded-lg active:bg-black/30 ${Platform.isTV ? 'h-1/2' : 'bottom-0'}`}
      />
      {/* The poster's edge, over the poster: purple for a TV's remote, else for a new one */}
      {(focused === 'poster' || isNew) && (
        <View
          pointerEvents="none"
          className={`absolute inset-0 rounded-lg border-2 ${focused === 'poster' ? 'border-ring' : 'border-highlight'}`}
        />
      )}

      {/* The action takes its own taps, and those beside it go through to the poster */}
      <Animated.View
        pointerEvents={isShown ? 'box-none' : 'none'}
        className="absolute inset-0 items-center justify-center"
        style={fade}
        onFocus={() => {
          setFocused('action');
        }}
      >
        {action}
      </Animated.View>
      {/* Takes the first tap. A TV's remote and a screen reader reach the poster and its action */}
      {!isShown && !Platform.isTV && (
        <Pressable
          accessible={false}
          accessibilityElementsHidden
          importantForAccessibility="no-hide-descendants"
          focusable={false}
          onPress={reveal}
          className="absolute inset-0"
        />
      )}
    </View>
  );
}

/** "★ 6.8 🇫🇷 2003", each detail when the Content has it, on the shade. */
function DetailsLine({details}: {details: PosterDetails}) {
  const {rating, originalLanguage, date} = details;
  return (
    <View className="flex-row flex-wrap items-center gap-x-1.5">
      {rating !== null && (
        // i18next-instrument-ignore: a star, the same in every language
        <Text className="text-xs font-semibold text-white">
          <Text className="text-warning">★</Text> {rating}
        </Text>
      )}
      {originalLanguage !== null && <Text className="text-xs">{originalLanguage.flag}</Text>}
      {date !== null && <Text className="text-xs text-white/80">{date}</Text>}
    </View>
  );
}
