import {Icon} from '@expo/ui';
import type {LibraryOffer} from '@watchclub/core/contents/play-state';
import {
  type OfferAction,
  type RequestableContent,
  type RequestedOffer,
  type RequestOffer,
  usePlayOrRequest,
} from '@watchclub/core/requests/requests';
import {SymbolView} from 'expo-symbols';
import type {ReactElement} from 'react';
import {useTranslation} from 'react-i18next';
import {ActivityIndicator, Platform, Pressable, Text, View} from 'react-native';
import {Circle, Svg} from 'react-native-svg';
import {toast} from 'sonner-native';
import {useCSSVariable} from 'uniwind';
import {DownloadButton} from '@/components/library/download-button';
import {MainButton} from '@/components/main-button';
import {PLAY_ICON, PlaySymbol} from '@/components/play-symbol';
import {PlayButton} from '@/components/playback/play-button';
import {RequestStatusSymbol} from '@/components/requests/request-status';

/** The circle that posters and rows show, in points, the ring around it, and the symbol inside it */
const CIRCLE_SIZE = 48;
const RING_WIDTH = 3;
const SYMBOL_SIZE = 24;

/** The symbols of Request and Download, for the platform's own button. Download's is a file's */
const REQUEST_ICON = Icon.select({
  ios: 'arrow.down',
  android: import('@expo/material-symbols/download.xml'),
});
const DOWNLOAD_ICON = Icon.select({
  ios: 'arrow.down.doc',
  android: import('@expo/material-symbols/file_save.xml'),
});

/**
 * A Content's main action on its screen and in its Conversations: Play once it's in the Library, or
 * Download for a Book, Request while the User can request it, or how far the Content Request they
 * follow got. It says why it's disabled: the Episode the User watches next is missing, or no Source
 * can download the Content.
 */
export function PlayOrRequestButton({content}: {content: RequestableContent}) {
  const offer = usePlayOrRequest(content);
  return offer.kind === 'requested' ? (
    <RequestProgress offer={offer} />
  ) : (
    <OfferButton offer={offer} />
  );
}

/** Whether the offer shows nothing: a TV has no browser to download with. */
function isHiddenOnTv(offer: LibraryOffer | RequestOffer): boolean {
  return Platform.isTV && offer.kind === 'download';
}

/**
 * The button that plays, downloads or requests a Content, disabled while it can't, which it says. A
 * TV shows no Download.
 */
export function OfferButton({offer}: {offer: LibraryOffer | RequestOffer}) {
  const {t} = useTranslation('core');
  if (isHiddenOnTv(offer)) {
    return null;
  }

  const {disabledReason} = offer;
  return (
    <View className="w-full items-center gap-related">
      <OfferPress
        offer={offer}
        render={({onPress, isLoading}) => (
          <MainButton
            label={isLoading ? t($ => $.core.contents.loading) : offer.label}
            symbol={offerIcon(offer)}
            onPress={onPress}
          />
        )}
      />
      {disabledReason !== null && (
        <Text className="text-center text-sm text-muted-foreground">{disabledReason}</Text>
      )}
    </View>
  );
}

/** Returns the symbol of Play, Download or Request, for the platform's own button. */
function offerIcon(offer: LibraryOffer | RequestOffer) {
  switch (offer.kind) {
    case 'play':
      return PLAY_ICON;
    case 'download':
      return DOWNLOAD_ICON;
    case 'request':
      return REQUEST_ICON;
  }
}

/**
 * The press on the offer, which `render` draws: Play plays the Media the API names, Download saves
 * its file, and Request asks for the Content. It has no `onPress` when there's nothing to do, such as
 * for an Episode that isn't in the Library, for a Content that no Source can download, or while the
 * app loads what the Content offers.
 */
function OfferPress({
  offer,
  render,
}: {
  offer: LibraryOffer | RequestOffer;
  render: (press: {onPress?: () => void; isLoading: boolean}) => ReactElement;
}) {
  if (offer.kind !== 'request') {
    const MediaButton = offer.kind === 'download' ? DownloadButton : PlayButton;
    return offer.mediaId === null ? (
      render({isLoading: false})
    ) : (
      <MediaButton
        mediaId={offer.mediaId}
        render={({press, isLoading}) => render({onPress: press, isLoading})}
      />
    );
  }

  const {action} = offer;
  if (action === null) {
    return render({isLoading: false});
  }
  return render({
    onPress: () => {
      sendRequest(action);
    },
    isLoading: false,
  });
}

/**
 * The same action in a circle, over a Content's poster or at the end of its row: its symbol alone,
 * and a ring around it once the User follows its Content Request.
 */
export function PlayOrRequestCircle({content}: {content: RequestableContent}) {
  const offer = usePlayOrRequest(content);
  return offer.kind === 'requested' ? (
    <ProgressRing offer={offer} />
  ) : (
    <OfferCircle offer={offer} />
  );
}

/**
 * The circle that plays, downloads or requests a Content. One with nothing to do lets taps through: over
 * a poster, they open the Content, and at the end of a row, where nothing is under it, they do
 * nothing. A TV shows no Download.
 */
export function OfferCircle({offer}: {offer: LibraryOffer | RequestOffer}) {
  if (isHiddenOnTv(offer)) {
    return null;
  }
  return (
    <OfferPress
      offer={offer}
      render={({onPress, isLoading}) => (
        <CircleButton offer={offer} onPress={onPress} isLoading={isLoading} />
      )}
    />
  );
}

/** The circle as a button, or without `onPress`, only showing what the Content offers. */
function CircleButton({
  offer,
  onPress,
  isLoading,
}: {
  offer: LibraryOffer | RequestOffer;
  onPress?: () => void;
  isLoading: boolean;
}) {
  if (onPress === undefined) {
    return (
      <View
        pointerEvents="none"
        // Screen readers read why it's disabled, which the circle has no room to show
        accessible
        accessibilityRole="button"
        accessibilityLabel={offer.labelWithTitle}
        accessibilityHint={offer.disabledReason ?? undefined}
        accessibilityState={{disabled: true}}
      >
        <ActionCircle offer={offer} hasAction={false} isLoading={false} />
      </View>
    );
  }

  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={offer.labelWithTitle}
      accessibilityState={{busy: isLoading}}
      onPress={onPress}
      // The outline shows that a TV's remote is on it
      className="rounded-full active:opacity-70 focus:outline-2 focus:outline-offset-2 focus:outline-ring"
    >
      <ActionCircle offer={offer} hasAction isLoading={isLoading} />
    </Pressable>
  );
}

/** The circle itself: the action's symbol on its fill, faded when the action isn't there. */
function ActionCircle({
  offer,
  hasAction,
  isLoading,
}: {
  offer: LibraryOffer | RequestOffer;
  /** Whether the offer has an action to do, which the circle shows on a full fill */
  hasAction: boolean;
  /** Whether it's finding out what to play or download */
  isLoading: boolean;
}) {
  const primaryForeground = String(useCSSVariable('--color-primary-foreground'));
  return (
    // On the screen's background, so the poster doesn't show through the faded fill
    <View
      style={{width: CIRCLE_SIZE, height: CIRCLE_SIZE}}
      className="items-center justify-center rounded-full bg-background"
    >
      <View
        style={{width: CIRCLE_SIZE, height: CIRCLE_SIZE}}
        className={`items-center justify-center rounded-full bg-primary ${hasAction ? '' : 'opacity-40'}`}
      >
        {isLoading ? (
          <ActivityIndicator color={primaryForeground} />
        ) : (
          <ActionSymbol offer={offer} color={primaryForeground} />
        )}
      </View>
    </View>
  );
}

/** Play, Download or Request, as a symbol. */
function ActionSymbol({offer, color}: {offer: LibraryOffer | RequestOffer; color: string}) {
  if (offer.kind === 'play') {
    return <PlaySymbol color={color} size={SYMBOL_SIZE} />;
  }
  return (
    <SymbolView
      name={
        offer.kind === 'download'
          ? // As a file, unlike a request
            {ios: 'arrow.down.doc', android: 'file_save'}
          : {ios: 'arrow.down', android: 'download'}
      }
      tintColor={color}
      size={SYMBOL_SIZE}
    />
  );
}

/** Requests the Content, and tells the User that it's on its way or that it failed. */
function sendRequest(requestContent: OfferAction): void {
  void requestContent().then(({isSent, text}) => {
    if (isSent) {
      toast.success(text);
    } else {
      toast.error(text);
    }
  });
}

/**
 * How far the Content Request got, in the button's spot and shaped like it, but quiet: its words
 * over a pink fill from the left, its percentage while it downloads and full once it's almost
 * ready.
 */
function RequestProgress({offer}: {offer: RequestedOffer}) {
  const foreground = String(useCSSVariable('--color-foreground'));
  return (
    <View
      accessible
      accessibilityLabel={offer.labelWithTitle}
      className="h-12 w-full max-w-sm justify-center overflow-hidden rounded-full border border-primary-border bg-primary-subtle px-cluster"
    >
      {offer.percent !== null && (
        <View
          className="absolute inset-y-0 left-0 bg-primary-ring"
          style={{width: `${offer.percent}%`}}
        />
      )}
      <View className="flex-row items-center justify-center gap-related">
        <RequestStatusSymbol
          status={offer.status}
          size={20}
          color={offer.status.kind === 'failed' ? undefined : foreground}
        />
        <Text className="shrink font-semibold text-base text-foreground" numberOfLines={1}>
          {offer.words}
        </Text>
      </View>
    </View>
  );
}

/**
 * The progress of the Content Request, in the circle's spot: its percentage in a ring while a Source
 * downloads it, full once it's almost ready, and its symbol in a grey circle once it's stuck.
 */
function ProgressRing({offer}: {offer: RequestedOffer}) {
  const [borderColor, primaryColor] = useCSSVariable(['--color-input', '--color-primary']).map(
    value => String(value),
  );
  const {percent, percentText, status, isStuck} = offer;
  const radius = (CIRCLE_SIZE - RING_WIDTH) / 2;
  const circumference = 2 * Math.PI * radius;

  return (
    <View
      // It has nothing to do, so it lets taps through, as a circle without an action does
      pointerEvents="none"
      accessible
      accessibilityRole={isStuck ? 'image' : 'progressbar'}
      accessibilityLabel={offer.labelWithTitle}
      accessibilityValue={
        isStuck || percent === null ? undefined : {min: 0, max: 100, now: percent}
      }
      style={{width: CIRCLE_SIZE, height: CIRCLE_SIZE}}
      className={`items-center justify-center rounded-full ${isStuck ? 'bg-secondary' : 'bg-background'}`}
    >
      {isStuck || percentText === null ? (
        <RequestStatusSymbol status={status} size={SYMBOL_SIZE} />
      ) : (
        <Text className="font-semibold text-foreground text-xs">{percentText}</Text>
      )}
      {!isStuck && (
        <Svg
          width={CIRCLE_SIZE}
          height={CIRCLE_SIZE}
          style={{position: 'absolute', transform: [{rotate: '-90deg'}]}}
        >
          <Circle
            cx={CIRCLE_SIZE / 2}
            cy={CIRCLE_SIZE / 2}
            r={radius}
            fill="none"
            stroke={borderColor}
            strokeWidth={RING_WIDTH}
          />
          {percent !== null && percent > 0 && (
            <Circle
              cx={CIRCLE_SIZE / 2}
              cy={CIRCLE_SIZE / 2}
              r={radius}
              fill="none"
              stroke={primaryColor}
              strokeWidth={RING_WIDTH}
              strokeLinecap="round"
              strokeDasharray={`${(circumference * percent) / 100} ${circumference}`}
            />
          )}
        </Svg>
      )}
    </View>
  );
}
