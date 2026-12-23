import type {ContinueWatchingContent, ContinueWatchingItem} from '@watchclub/api';
import type {PlayOffer} from '@watchclub/core/contents/play-state';
import {
  type ContinueWatching,
  useContinueWatchingCard,
} from '@watchclub/core/watch-progress/watch-progress';
import {SymbolView} from 'expo-symbols';
import {useTranslation} from 'react-i18next';
import {ActivityIndicator, Pressable, Text, View} from 'react-native';
import {toast} from 'sonner-native';
import {useCSSVariable} from 'uniwind';
import {openContentScreen} from '@/components/contents/content-screen';
import {Poster} from '@/components/contents/poster';
import {SizedImage} from '@/components/contents/sized-image';
import {WatchedPercentBar} from '@/components/contents/watched-percent-bar';
import {PlayButton} from '@/components/playback/play-button';
import {OfferButton} from '@/components/requests/play-or-request-button';
import {ScrollRow} from '@/components/scroll-row';

/**
 * The User's Continue Watching on Home, as on the web app: the latest in the spotlight, and the
 * others in Up next. Nothing when it's empty.
 *
 * Both show the Content's backdrop, never an Episode's still, which could spoil it.
 */
export function ContinueWatchingSections({continueWatching}: {continueWatching: ContinueWatching}) {
  const {items, hide} = continueWatching;
  const [latest, ...upNext] = items;
  if (!latest) {
    return null;
  }

  /** Hides the item, and tells the User once it's saved, or that it failed. */
  function hideItem(item: ContinueWatchingItem) {
    void hide(item).then(message => {
      if (message === null) {
        return;
      }
      if (message.isHidden) {
        toast.success(message.text);
      } else {
        toast.error(message.text);
      }
    });
  }

  return (
    <>
      <Spotlight
        item={latest}
        onHide={() => {
          hideItem(latest);
        }}
      />
      {upNext.length > 0 && <UpNext items={upNext} onHide={hideItem} />}
    </>
  );
}

/**
 * The latest item, on its backdrop from edge to edge, which fades at the bottom so that the text
 * stays readable. Without a backdrop, its blurred poster.
 */
function Spotlight({item, onHide}: {item: ContinueWatchingItem; onHide: () => void}) {
  const {t} = useTranslation('core');
  const {play, watched, timeLeft} = useContinueWatchingCard(item);
  const {content} = item;
  const picture = content.backdrop ?? content.poster;

  return (
    // Only as tall as its text when there's no picture to show
    <View className={`justify-end gap-group px-4 pt-section ${picture ? 'min-h-110' : ''}`}>
      {picture && (
        <View
          className="absolute inset-0"
          accessibilityElementsHidden
          importantForAccessibility="no-hide-descendants"
        >
          <SizedImage
            image={picture}
            style={{flex: 1}}
            blurRadius={content.backdrop ? undefined : 40}
          />
          <View className="absolute inset-0 bg-linear-to-t from-background via-background/70 to-background/0" />
        </View>
      )}
      <View className="gap-related">
        <Text accessibilityRole="header" className="font-heading text-sm text-muted-foreground">
          {t($ => $.core.home.continueWatching)}
        </Text>
        <Pressable
          accessibilityRole="button"
          onPress={() => {
            openContentScreen(content);
          }}
          className="rounded-sm active:opacity-70 focus:bg-accent"
        >
          <Text numberOfLines={3} className="font-heading text-3xl text-foreground">
            {content.title}
          </Text>
        </Pressable>
        {timeLeft !== null && (
          <View className="flex-row items-center gap-related">
            {watched && (
              <View className="h-1 w-24 overflow-hidden rounded-full">
                <WatchedPercentBar watched={watched} />
              </View>
            )}
            <Text className="text-sm text-muted-foreground">{timeLeft}</Text>
          </View>
        )}
      </View>
      <View className="flex-row items-start gap-related">
        <View className="flex-1">
          <OfferButton offer={play} />
        </View>
        <SpotlightHideButton content={content} onPress={onHide} />
      </View>
    </View>
  );
}

/** Hide, beside Play in the spotlight, and quieter. */
function SpotlightHideButton({
  content,
  onPress,
}: {
  content: ContinueWatchingContent;
  onPress: () => void;
}) {
  const {t} = useTranslation('core');
  const mutedForeground = String(useCSSVariable('--color-muted-foreground'));
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={t($ => $.core.home.hideContent, {title: content.title})}
      onPress={onPress}
      className="h-12 flex-row items-center gap-related rounded-full px-4 active:bg-pressed focus:bg-accent"
    >
      <HideSymbol color={mutedForeground} />
      <Text className="text-base font-semibold text-muted-foreground">
        {t($ => $.core.home.hide)}
      </Text>
    </Pressable>
  );
}

/** The crossed-out eye of the buttons that hide a Content. */
function HideSymbol({color}: {color: string}) {
  return (
    <SymbolView name={{ios: 'eye.slash', android: 'visibility_off'}} tintColor={color} size={20} />
  );
}

/** The items after the latest, in a row that scrolls sideways. */
function UpNext({
  items,
  onHide,
}: {
  items: ContinueWatchingItem[];
  onHide: (item: ContinueWatchingItem) => void;
}) {
  const {t} = useTranslation('core');
  return (
    <View className="gap-3">
      <Text accessibilityRole="header" className="px-4 font-heading text-xl text-foreground">
        {t($ => $.core.home.upNext)}
      </Text>
      <ScrollRow contentContainerClassName="gap-4 px-4">
        {items.map(item => (
          <UpNextCard
            key={item.content.id}
            item={item}
            onHide={() => {
              onHide(item);
            }}
          />
        ))}
      </ScrollRow>
    </View>
  );
}

/** An item in Up next: its picture plays it, and its title opens the Content's screen. */
function UpNextCard({item, onHide}: {item: ContinueWatchingItem; onHide: () => void}) {
  const {t} = useTranslation('core');
  const foreground = String(useCSSVariable('--color-foreground'));
  const {play, watched, details} = useContinueWatchingCard(item);
  const {content} = item;

  return (
    <View className="w-64 gap-related">
      <View className="overflow-hidden rounded-card">
        <PlayPicture content={content} play={play} details={details} />
        {/* Beside the button rather than in it, where screen readers would skip it */}
        {watched && <WatchedPercentBar watched={watched} />}
      </View>
      <Pressable
        accessibilityRole="button"
        accessibilityLabel={t($ => $.core.home.hideContent, {title: content.title})}
        onPress={onHide}
        className="absolute top-0 right-0 p-1.5 active:opacity-70"
      >
        <View className="size-9 items-center justify-center rounded-full border border-border bg-secondary focus:border-ring">
          <HideSymbol color={foreground} />
        </View>
      </Pressable>
      <Pressable
        accessibilityRole="button"
        onPress={() => {
          openContentScreen(content);
        }}
        className="rounded-sm active:opacity-70 focus:bg-accent"
      >
        <Text numberOfLines={1} className="text-base font-semibold text-foreground">
          {content.title}
        </Text>
        <Text numberOfLines={1} className="text-sm text-muted-foreground">
          {details}
        </Text>
      </Pressable>
    </View>
  );
}

/**
 * The picture that plays the item. Disabled while what the User watches next isn't in the Library,
 * which `details` says.
 */
function PlayPicture({
  content,
  play,
  details,
}: {
  content: ContinueWatchingContent;
  play: PlayOffer;
  details: string;
}) {
  /** Returns the picture as a button, which `onPress` enables. */
  const picture = (onPress?: () => void, isLoading = false) => (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={play.labelWithTitle}
      accessibilityHint={details}
      accessibilityState={{busy: isLoading, disabled: onPress === undefined}}
      disabled={onPress === undefined}
      onPress={onPress}
      className="aspect-video bg-accent active:opacity-70 focus:opacity-70"
    >
      <ContentPicture content={content} />
      <View className="absolute inset-0 items-center justify-center">
        <View className="size-12 items-center justify-center rounded-full bg-black/60">
          {isLoading ? (
            <ActivityIndicator color="white" />
          ) : (
            <SymbolView
              name={{ios: 'play.fill', android: 'play_arrow'}}
              tintColor={onPress === undefined ? 'rgb(255 255 255 / 40%)' : 'white'}
              size={24}
            />
          )}
        </View>
      </View>
    </Pressable>
  );

  return play.mediaId === null ? (
    picture()
  ) : (
    <PlayButton mediaId={play.mediaId} render={({press, isLoading}) => picture(press, isLoading)} />
  );
}

/** The Content's backdrop, else its poster in the middle, else its title. */
function ContentPicture({content}: {content: ContinueWatchingContent}) {
  if (content.backdrop) {
    return <SizedImage image={content.backdrop} style={{flex: 1}} />;
  }
  return (
    <View className="flex-1 items-center justify-center">
      {content.poster ? (
        <Poster image={content.poster} width={96} />
      ) : (
        <Text numberOfLines={2} className="px-4 text-center font-heading text-lg text-foreground">
          {content.title}
        </Text>
      )}
    </View>
  );
}
