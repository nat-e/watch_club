import {Button} from '@expo/ui';
import {clip, background as composeBackground, height} from '@expo/ui/jetpack-compose/modifiers';
import {
  buttonBorderShape,
  shapes,
  background as swiftUiBackground,
} from '@expo/ui/swift-ui/modifiers';
import {useMutation, useQuery} from '@tanstack/react-query';
import type {Content} from '@watchclub/api';
import {availabilityQuery, contentRequestMutation} from '@watchclub/core/requests/requests';
import {useTranslation} from 'react-i18next';
import {View} from 'react-native';
import {toast} from 'sonner-native';
import {useCSSVariable} from 'uniwind';
import {Host} from '@/components/host';
import {RequestStatus} from '@/components/requests/request-status';

/**
 * A Content's main action on its screen: Play once it's in the Library, disabled until Users can
 * play it, Request while the User can request it, or the status of the Content Request they follow.
 * Request stays disabled while it loads, and for the Content Types that can't be requested yet.
 */
export function PlayOrRequestButton({content}: {content: Content}) {
  const {t} = useTranslation('core');
  const {data: availability} = useQuery(availabilityQuery(content.id));
  const request = useMutation(contentRequestMutation);

  switch (availability?.kind) {
    case 'requested':
      return (
        <View className="h-12 w-full max-w-sm justify-center rounded-full border border-border bg-secondary px-5">
          <RequestStatus status={availability.status} />
        </View>
      );
    case 'in_library':
      return <MainButton label={t($ => $.core.contents.play)} />;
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
                      toast.success(t($ => $.core.contents.requestSent, {title: content.title}));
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
