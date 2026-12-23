import {Button, Text as NativeText} from '@expo/ui';
import {clip, background as composeBackground, height} from '@expo/ui/jetpack-compose/modifiers';
import {
  buttonBorderShape,
  controlSize,
  frame,
  shapes,
  background as swiftUiBackground,
} from '@expo/ui/swift-ui/modifiers';
import type {PlayOffer} from '@watchclub/core/contents/play-state';
import {
  type OfferAction,
  type RequestableContent,
  type RequestedOffer,
  type RequestOffer,
  usePlayOrRequest,
} from '@watchclub/core/requests/requests';
import {router} from 'expo-router';
import {SymbolView} from 'expo-symbols';
import {Pressable, Text, View} from 'react-native';
import {Circle, Svg} from 'react-native-svg';
import {toast} from 'sonner-native';
import {useCSSVariable} from 'uniwind';
import {Host} from '@/components/host';
import {RequestStatusSymbol} from '@/components/requests/request-status';

/** The circle that posters and rows show, in points, the ring around it, and the symbol inside it */
const CIRCLE_SIZE = 44;
const RING_WIDTH = 3;
const SYMBOL_SIZE = 20;

/**
 * A Content's main action on its screen and in its Conversations: Play once it's in the Library, or
 * Read for a Book, disabled until Users can read it, Request while the User can request it, or how
 * far the Content Request they follow got. While the Episode the User watches next is missing, Play
 * is disabled, and says so.
 */
export function PlayOrRequestButton({content}: {content: RequestableContent}) {
  const offer = usePlayOrRequest(content);
  return offer.kind === 'requested' ? (
    <RequestProgress offer={offer} />
  ) : (
    <OfferButton offer={offer} />
  );
}

/** The button that plays, reads or requests a Content, disabled while it can't, which it says. */
export function OfferButton({offer}: {offer: PlayOffer | RequestOffer}) {
  const message = offer.kind === 'play' ? offer.missingMessage : null;
  return (
    <View className="w-full items-center gap-related">
      <MainButton label={offer.label} onPress={offerPress(offer)} />
      {message !== null && (
        <Text className="text-center text-sm text-muted-foreground">{message}</Text>
      )}
    </View>
  );
}

/**
 * The same action in a circle, over a Content's poster or at the end of its row: its symbol alone,
 * and a ring around it once the User follows its Content Request, as in the Phoenix app.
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
 * The circle that plays, reads or requests a Content. One with nothing to do lets taps through: over
 * a poster, they open the Content, and at the end of a row, where nothing is under it, they do
 * nothing.
 */
export function OfferCircle({offer}: {offer: PlayOffer | RequestOffer}) {
  // Without anything to do, such as Play on a Book, it only shows what the Content offers
  const press = offerPress(offer);
  if (press === undefined) {
    return (
      <View
        pointerEvents="none"
        accessibilityRole="button"
        accessibilityLabel={offer.labelWithTitle}
        accessibilityHint={offer.kind === 'play' ? (offer.missingMessage ?? undefined) : undefined}
        accessibilityState={{disabled: true}}
      >
        <ActionCircle offer={offer} hasAction={false} />
      </View>
    );
  }

  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={offer.labelWithTitle}
      onPress={press}
      className="rounded-full active:opacity-70"
    >
      <ActionCircle offer={offer} hasAction />
    </Pressable>
  );
}

/** The circle itself: the action's symbol on its fill, faded when the action isn't there. */
function ActionCircle({
  offer,
  hasAction,
}: {
  offer: PlayOffer | RequestOffer;
  /** Whether the offer has an action to do, which the circle shows on a full fill */
  hasAction: boolean;
}) {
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
        <ActionSymbol offer={offer} />
      </View>
    </View>
  );
}

/** Play, Read or Request, as the platform's symbol. */
function ActionSymbol({offer}: {offer: PlayOffer | RequestOffer}) {
  const primaryForeground = String(useCSSVariable('--color-primary-foreground'));

  /** Returns the symbol of the offer's action, on each platform. */
  function symbolName() {
    if (offer.kind !== 'play') {
      return {ios: 'arrow.down', android: 'download'} as const;
    }
    return offer.isBook
      ? ({ios: 'book', android: 'book_2'} as const)
      : ({ios: 'play.fill', android: 'play_arrow'} as const);
  }

  return <SymbolView name={symbolName()} tintColor={primaryForeground} size={SYMBOL_SIZE} />;
}

/**
 * Returns what a press on the offer does: Play opens the Player on the Media the API names, and
 * Request asks for the Content. None when there's nothing to do, such as Play on a Book, which
 * Users can't read yet, or on an Episode that isn't in the Library, or while the app loads what the
 * Content offers.
 */
function offerPress(offer: PlayOffer | RequestOffer): (() => void) | undefined {
  if (offer.kind === 'play') {
    const {mediaId} = offer;
    return mediaId === null
      ? undefined
      : () => {
          router.push({pathname: '/watch/[mediaId]', params: {mediaId}});
        };
  }

  const {action} = offer;
  return action === null
    ? undefined
    : () => {
        sendRequest(action);
      };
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

/** The platform's filled button, as wide as the screen's content, and disabled without `onPress`. */
function MainButton({label, onPress}: {label: string; onPress?: () => void}) {
  const background = String(useCSSVariable('--color-background'));
  return (
    <Host matchContents={{vertical: true}} style={{width: '100%', maxWidth: 384}}>
      <Button
        variant="filled"
        disabled={onPress === undefined}
        onPress={onPress ?? (() => undefined)}
        // On the page's background, in the button's pill shape, so the backdrop doesn't show
        // through its see-through disabled fill: Android's, then iOS's. On Android, it's as tall
        // as its touch area, which the background would otherwise show around it as a dark ring
        modifiers={[
          height(48),
          clip({type: 'circle'}),
          composeBackground(background),
          controlSize('large'),
          buttonBorderShape('capsule'),
          swiftUiBackground(background, shapes.capsule()),
        ]}
      >
        {/* iOS sizes a button after its label */}
        <NativeText modifiers={[frame({maxWidth: Number.POSITIVE_INFINITY})]}>{label}</NativeText>
      </Button>
    </Host>
  );
}

/**
 * How far the Content Request got, in the button's spot and shaped like it, but quiet: its words
 * over a pink fill from the left, its percentage while it downloads and full once it's almost
 * ready, as in the Phoenix app.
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
