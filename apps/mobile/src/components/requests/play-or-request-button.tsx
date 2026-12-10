import {Button} from '@expo/ui';
import {clip, background as composeBackground, height} from '@expo/ui/jetpack-compose/modifiers';
import {
  buttonBorderShape,
  shapes,
  background as swiftUiBackground,
} from '@expo/ui/swift-ui/modifiers';
import {useMutation, useQuery} from '@tanstack/react-query';
import type {Content, ContentRequestStatus, RecommendedContent} from '@watchclub/api';
import {usePlayLabel} from '@watchclub/core/contents/content';
import {mediaQuery} from '@watchclub/core/contents/media';
import {mediaToPlay} from '@watchclub/core/playback/player';
import {
  availabilityQuery,
  contentRequestMutation,
  downloadedPercent,
  useRequestSentMessage,
  useRequestStatusWords,
} from '@watchclub/core/requests/requests';
import {router} from 'expo-router';
import {useTranslation} from 'react-i18next';
import {Text, View} from 'react-native';
import {toast} from 'sonner-native';
import {useCSSVariable} from 'uniwind';
import {Host} from '@/components/host';
import {RequestStatusSymbol} from '@/components/requests/request-status';

/**
 * A Content's main action on its screen and in its Conversations: Play once it's in the Library, or
 * Read for a Book, disabled until Users can play or read it, Request while the User can request it,
 * or the status of the Content Request they follow. Request stays disabled while it loads, and for
 * the Content Types that can't be requested yet.
 */
export function PlayOrRequestButton({content}: {content: Content | RecommendedContent}) {
  const {t} = useTranslation('core');
  const {data: availability} = useQuery(availabilityQuery(content.id));
  // The Media to play, which only a Content in the Library has
  const {data: media} = useQuery({
    ...mediaQuery(content.id),
    enabled: availability?.kind === 'in_library' && content.content_type !== 'book',
  });
  const request = useMutation(contentRequestMutation);
  const playLabel = usePlayLabel(content.content_type);
  const requestSentMessage = useRequestSentMessage(content.title, content.content_type);

  switch (availability?.kind) {
    case 'requested':
      return <RequestProgress title={content.title} status={availability.status} />;
    case 'in_library': {
      // Reading a Book isn't built yet, and a Content whose Media are still loading can't play
      const toPlay = content.content_type === 'book' || !media ? undefined : mediaToPlay(media);
      return (
        <MainButton
          label={playLabel}
          onPress={
            toPlay &&
            (() => router.push({pathname: '/watch/[mediaId]', params: {mediaId: toPlay.id}}))
          }
        />
      );
    }
    case 'requestable':
      return (
        <MainButton
          label={t($ => $.core.contents.request)}
          onPress={
            request.isPending
              ? undefined
              : () => {
                  request.mutate(content.id, {
                    onSuccess: () => {
                      toast.success(requestSentMessage);
                    },
                    onError: () => {
                      toast.error(t($ => $.core.contents.requestFailed));
                    },
                  });
                }
          }
        />
      );
    case 'unrequestable':
    case undefined:
      return <MainButton label={t($ => $.core.contents.request)} />;
  }
}

/** The platform's filled button, as wide as the screen's content, and disabled without `onPress`. */
function MainButton({label, onPress}: {label: string; onPress?: () => void}) {
  const background = String(useCSSVariable('--color-background'));
  return (
    <Host matchContents={{vertical: true}} style={{width: '100%', maxWidth: 384}}>
      <Button
        variant="filled"
        label={label}
        disabled={onPress === undefined}
        onPress={onPress ?? (() => undefined)}
        // On the page's background, in the button's pill shape, so the backdrop doesn't show
        // through its see-through disabled fill: Android's, then iOS's. On Android, it's as tall
        // as its touch area, which the background would otherwise show around it as a dark ring
        modifiers={[
          height(48),
          clip({type: 'circle'}),
          composeBackground(background),
          buttonBorderShape('capsule'),
          swiftUiBackground(background, shapes.capsule()),
        ]}
      />
    </Host>
  );
}

/**
 * How far the Content Request got, in the button's spot and shaped like it, but quiet: its words
 * over a pink fill from the left, its percentage while it downloads and full once it's almost
 * ready, as in the Phoenix app.
 */
function RequestProgress({title, status}: {title: string; status: ContentRequestStatus}) {
  const {t} = useTranslation('core');
  const statusWords = useRequestStatusWords();
  const foreground = String(useCSSVariable('--color-foreground'));
  const words = statusWords(status);
  const percent = status.kind === 'importing' ? 100 : downloadedPercent(status);
  return (
    <View
      accessible
      accessibilityLabel={t($ => $.core.contents.requestStatus, {title, status: words})}
      className="h-12 w-full max-w-sm justify-center overflow-hidden rounded-full border border-primary-border bg-primary-subtle px-cluster"
    >
      {percent !== null && (
        <View
          className="absolute inset-y-0 left-0 bg-primary-ring"
          style={{width: `${percent}%`}}
        />
      )}
      <View className="flex-row items-center justify-center gap-related">
        <RequestStatusSymbol
          status={status}
          size={20}
          color={status.kind === 'failed' ? undefined : foreground}
        />
        <Text className="shrink text-base font-semibold text-foreground" numberOfLines={1}>
          {words}
        </Text>
      </View>
    </View>
  );
}
