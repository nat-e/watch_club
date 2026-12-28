import type {PosterContent} from '@watchclub/api';
import {type PosterDetails, posterDetails} from '@watchclub/core/contents/content';
import {usePosterReveal} from '@watchclub/core/contents/poster-reveal';
import {usePosterRecommenders} from '@watchclub/core/conversations/words';
import {useWatchBadge} from '@watchclub/core/watch-progress/watch-progress';
import {useFocusEffect} from 'expo-router';
import {useCallback, useState} from 'react';
import {useTranslation} from 'react-i18next';
import {Platform, Pressable, Text, View} from 'react-native';
import Animated from 'react-native-reanimated';
import {UserAvatars} from '@/components/accounts/user-avatar';
import {openContentScreen} from '@/components/contents/content-screen';
import {Poster} from '@/components/contents/poster';
import {WatchBadgeSymbol} from '@/components/contents/watch-badge-symbol';
import {NewBadge} from '@/components/new-badge';
import {PlayOrRequestCircle} from '@/components/requests/play-or-request-button';
import {useIsScreenReaderOn} from '@/screen-reader';

/** The time the title and the action take to fade in or out */
const FADE_MS = 200;

/**
 * A Content's poster that opens its screen, in Browse, on Home and in My Requests, `width` points
 * wide, as the web app's poster card. The first tap shows its title over a shade, with its rating,
 * original language and year, and its Play or Request button, and the next one opens the Content or
 * does the action. A tap elsewhere or another screen hides them, and so does a scroll, which the
 * lists that hold posters tell with `hideRevealedPoster`. One the User watched or is watching has a
 * badge, and one that friends recommended to them has their avatars.
 *
 * They also show while a TV's remote is on the poster or its action, and always with a screen reader,
 * which reaches both.
 */
export function PosterCard({
  content,
  width,
  isNew = false,
}: {
  content: PosterContent;
  width: number;
  /** Whether it's ringed, with a New badge */
  isNew?: boolean;
}) {
  const {t, i18n} = useTranslation('core');
  const watchBadge = useWatchBadge(content);
  const recommenders = usePosterRecommenders(content.recommenders);
  const {isRevealed, reveal, hide} = usePosterReveal();
  const isScreenReaderOn = useIsScreenReaderOn();
  const [focused, setFocused] = useState<'poster' | 'action' | null>(null);
  const isShown = isRevealed || isScreenReaderOn || focused !== null;
  const fade = {
    opacity: isShown ? 1 : 0,
    transitionProperty: 'opacity',
    transitionDuration: FADE_MS,
  } as const;

  // Leaving the screen, such as for the Content's or the Player's, hides it for when they come back
  useFocusEffect(useCallback(() => hide, [hide]));

  const spokenDetails = [recommenders?.label, watchBadge?.label].filter(
    label => label !== undefined,
  );
  return (
    <View
      style={{width}}
      onTouchStart={event => {
        // The app's root hides the revealed poster on any other touch
        if (isRevealed) {
          event.stopPropagation();
        }
      }}
      onBlur={() => {
        setFocused(null);
      }}
    >
      <Poster
        image={content.poster}
        width={width}
        placeholderSymbol={{ios: 'photo', android: 'image'}}
      />
      {/* The watched badge goes under the New one, or in the corner beside the recommenders. The New
          one then moves under them, on the left, when it doesn't fit: both stay off the action */}
      <View
        pointerEvents="none"
        accessibilityElementsHidden
        importantForAccessibility="no-hide-descendants"
        className={`absolute inset-x-1.5 top-1.5 gap-tight ${recommenders ? 'flex-row items-start' : 'items-end'}`}
      >
        {(recommenders || isNew) && (
          <View className="shrink grow flex-row flex-wrap items-start gap-tight">
            {recommenders && (
              <View className="mr-auto">
                <UserAvatars users={recommenders.users} />
              </View>
            )}
            {isNew && (
              <NewBadge className={watchBadge ? undefined : 'ml-auto'}>
                {t($ => $.core.myRequests.new)}
              </NewBadge>
            )}
          </View>
        )}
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
          <DetailsLine details={posterDetails(content, i18n.language)} />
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
        <PlayOrRequestCircle content={content} />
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

/** "★ 6.8 🇫🇷 2003", each detail when the Content has it, on the shade, or nothing. */
function DetailsLine({details}: {details: PosterDetails}) {
  const {rating, originalLanguage, date} = details;
  if (rating === null && originalLanguage === null && date === null) {
    return null;
  }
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
