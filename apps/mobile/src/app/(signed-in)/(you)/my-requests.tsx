import {useMutation, useQueryClient} from '@tanstack/react-query';
import type {ReadyRequest, RequestedContent, RequestOnTheWay} from '@watchclub/api';
import {useReadyPlayOffer} from '@watchclub/core/contents/play-state';
import {
  markRequestsSeen,
  stopNotificationsMutation,
  useMyRequests,
} from '@watchclub/core/requests/requests';
import {router, useFocusEffect} from 'expo-router';
import {SymbolView} from 'expo-symbols';
import {useCallback} from 'react';
import {useTranslation} from 'react-i18next';
import {ActivityIndicator, Pressable, ScrollView, Text, View} from 'react-native';
import {toast} from 'sonner-native';
import {useCSSVariable} from 'uniwind';
import {openContentScreen} from '@/components/contents/content-screen';
import {Poster} from '@/components/contents/poster';
import {StatusScreen} from '@/components/layouts/status-screen';
import {NewBadge} from '@/components/new-badge';
import {OfferCircle, PlayOrRequestCircle} from '@/components/requests/play-or-request-button';
import {RequestStatus} from '@/components/requests/request-status';
import {ScrollRow} from '@/components/scroll-row';

/** How wide the posters of On the way show, in points, with room for Play over them */
const ON_THE_WAY_POSTER_WIDTH = 64;

/**
 * My Requests, where Users follow the Content they requested: those ready to watch, then those on
 * the way. Leaving it saves that the User saw the Unseen ones.
 */
export default function MyRequests() {
  const {t} = useTranslation('core');
  const queryClient = useQueryClient();
  const {status, ready, onTheWay, retry} = useMyRequests();
  useFocusEffect(
    useCallback(
      () => () => {
        void markRequestsSeen(queryClient);
      },
      [queryClient],
    ),
  );

  switch (status) {
    case 'loading':
      return (
        <View className="flex-1 items-center justify-center">
          <ActivityIndicator accessibilityLabel={t($ => $.core.contents.loading)} />
        </View>
      );
    case 'failed':
      return (
        <StatusScreen
          description={t($ => $.core.errors.somethingWentWrong)}
          actions={[{label: t($ => $.core.controls.tryAgain), onPress: retry}]}
        />
      );
    case 'done':
      break;
  }
  if (ready.length === 0 && onTheWay.length === 0) {
    return (
      <StatusScreen
        title={t($ => $.core.myRequests.emptyTitle)}
        description={t($ => $.core.myRequests.emptyDescription)}
        actions={[
          {
            label: t($ => $.core.myRequests.browse),
            onPress: () => {
              router.navigate('/browse');
            },
          },
        ]}
      />
    );
  }
  return (
    <ScrollView contentInsetAdjustmentBehavior="automatic" contentContainerClassName="gap-6 py-4">
      {ready.length > 0 && <ReadyToWatch requests={ready} />}
      {onTheWay.length > 0 && <OnTheWay requests={onTheWay} />}
    </ScrollView>
  );
}

/**
 * The Completed Content Requests the User follows, as posters in a row that scrolls sideways, with
 * their Play or Request button, as in Browse. Those completed since they last opened My Requests
 * lead, with a New badge.
 */
function ReadyToWatch({requests}: {requests: ReadyRequest[]}) {
  const {t} = useTranslation('core');
  return (
    <View className="gap-3">
      <Text accessibilityRole="header" className="px-4 font-heading text-xl text-foreground">
        {t($ => $.core.myRequests.ready)}
      </Text>
      <ScrollRow contentContainerClassName="gap-4 px-4">
        {requests.map(({content, is_unseen: isNew}) => (
          <View key={content.id} className="w-28">
            <Pressable
              accessibilityRole="button"
              accessibilityLabel={
                isNew
                  ? t($ => $.core.myRequests.newRequestLabel, {title: content.title})
                  : content.title
              }
              onPress={() => {
                openContentScreen(content);
              }}
              className="gap-2 rounded-lg focus:bg-accent"
            >
              <View className={isNew ? 'rounded-xl border-2 border-highlight' : undefined}>
                <Poster image={content.poster} width={isNew ? 108 : 112} />
                {isNew && (
                  <NewBadge className="absolute top-related right-related">
                    {t($ => $.core.myRequests.new)}
                  </NewBadge>
                )}
              </View>
              <Text className="text-sm font-medium text-foreground" numberOfLines={2}>
                {content.title}
              </Text>
            </Pressable>
            {/* Over the middle of the poster, which taps beside the circle still open */}
            <View
              pointerEvents="box-none"
              className="absolute inset-x-0 top-0 aspect-2/3 items-center justify-center"
            >
              <PlayOrRequestCircle content={content} />
            </View>
          </View>
        ))}
      </ScrollRow>
    </View>
  );
}

/**
 * The Content Requests the User follows that aren't Completed, with their status, and a button that
 * stops getting notified about each. Those followed since they last opened My Requests lead, with a
 * New badge.
 */
function OnTheWay({requests}: {requests: RequestOnTheWay[]}) {
  const {t} = useTranslation('core');
  return (
    <View className="gap-1">
      <Text accessibilityRole="header" className="px-4 font-heading text-xl text-foreground">
        {t($ => $.core.myRequests.onTheWay)}
      </Text>
      {requests.map(request => (
        <View key={request.content.id} className="flex-row items-center gap-2 pr-2">
          <Pressable
            accessibilityRole="button"
            onPress={() => {
              openContentScreen(request.content);
            }}
            className="flex-1 flex-row items-center gap-4 py-2 pl-4 active:bg-pressed focus:bg-accent"
          >
            <Poster image={request.content.poster} width={ON_THE_WAY_POSTER_WIDTH} />
            <View className="flex-1 gap-1.5">
              <View className="flex-row items-center gap-2">
                <Text className="shrink text-base font-semibold text-foreground" numberOfLines={2}>
                  {request.content.title}
                </Text>
                {request.is_unseen && <NewBadge>{t($ => $.core.myRequests.new)}</NewBadge>}
              </View>
              <RequestStatus request={request} />
            </View>
          </Pressable>
          <PlayOverPoster content={request.content} />
          <StopGettingNotifiedButton content={request.content} />
        </View>
      ))}
    </View>
  );
}

/**
 * Play, over the poster at the start of a row of On the way, once what the User watches next is in
 * the Library.
 */
function PlayOverPoster({content}: {content: RequestedContent}) {
  const playOffer = useReadyPlayOffer(content);
  if (playOffer === null) {
    return null;
  }
  return (
    <View
      pointerEvents="box-none"
      className="absolute inset-y-0 left-4 items-center justify-center"
      style={{width: ON_THE_WAY_POSTER_WIDTH}}
    >
      <OfferCircle offer={playOffer} />
    </View>
  );
}

/** The button that stops getting notified about a Content Request, which leaves My Requests. */
function StopGettingNotifiedButton({content}: {content: RequestedContent}) {
  const {t} = useTranslation('core');
  const mutedForeground = String(useCSSVariable('--color-muted-foreground'));
  const stop = useMutation(stopNotificationsMutation);
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={t($ => $.core.myRequests.stopGettingNotifiedAbout, {
        title: content.title,
      })}
      disabled={stop.isPending}
      onPress={() => {
        stop.mutate(content.id, {
          onError: () => {
            toast.error(t($ => $.core.errors.somethingWentWrong));
          },
        });
      }}
      className="size-11 items-center justify-center rounded-full active:bg-pressed focus:bg-accent"
    >
      <SymbolView name={{ios: 'xmark', android: 'close'}} tintColor={mutedForeground} size={18} />
    </Pressable>
  );
}
