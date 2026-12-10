import {useMutation, useQueryClient} from '@tanstack/react-query';
import type {ReadyRequest, RequestedContent, RequestOnTheWay} from '@watchclub/api';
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
import {RequestStatus} from '@/components/requests/request-status';
import {ScrollRow} from '@/components/scroll-row';

/**
 * My Requests, where Users follow the Content they requested: those ready to watch, then those on
 * the way. Leaving it saves that the User saw the Unseen ones.
 */
export default function MyRequests() {
  const {t} = useTranslation('core');
  const queryClient = useQueryClient();
  const {status, ready, onTheWay, instanceAdministrator, retry} = useMyRequests();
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
      {onTheWay.length > 0 && (
        <OnTheWay requests={onTheWay} instanceAdministrator={instanceAdministrator} />
      )}
    </ScrollView>
  );
}

/**
 * The Completed Content Requests the User follows, as posters in a row that scrolls sideways. Those
 * completed since they last opened My Requests lead, with a New badge.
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
          <Pressable
            key={content.id}
            accessibilityRole="button"
            accessibilityLabel={
              isNew
                ? t($ => $.core.myRequests.newRequestLabel, {title: content.title})
                : content.title
            }
            onPress={() => {
              openContentScreen(content);
            }}
            className="w-28 gap-2 rounded-lg focus:bg-accent"
          >
            <View className={isNew ? 'rounded-xl border-2 border-highlight' : undefined}>
              <Poster image={content.poster} width={isNew ? 108 : 112} />
              {isNew && <NewBadge className="absolute top-related right-related" />}
            </View>
            <Text className="text-sm font-medium text-foreground" numberOfLines={2}>
              {content.title}
            </Text>
          </Pressable>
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
function OnTheWay({
  requests,
  instanceAdministrator,
}: {
  requests: RequestOnTheWay[];
  /** The Instance Administrator's Username, whom a stuck request's words name */
  instanceAdministrator: string;
}) {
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
            <Poster image={request.content.poster} width={48} />
            <View className="flex-1 gap-1.5">
              <View className="flex-row items-center gap-2">
                <Text className="shrink text-base font-semibold text-foreground" numberOfLines={2}>
                  {request.content.title}
                </Text>
                {request.is_unseen && <NewBadge />}
              </View>
              <RequestStatus request={request} instanceAdministrator={instanceAdministrator} />
            </View>
          </Pressable>
          <StopGettingNotifiedButton content={request.content} />
        </View>
      ))}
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

/** The badge of a Content Request the User hasn't seen in My Requests yet. */
function NewBadge({className}: {className?: string}) {
  const {t} = useTranslation('core');
  return (
    <Text
      className={`overflow-hidden rounded-full border border-highlight-border bg-highlight-subtle px-related py-0.5 text-xs font-semibold text-highlight ${className ?? ''}`}
    >
      {t($ => $.core.myRequests.new)}
    </Text>
  );
}
