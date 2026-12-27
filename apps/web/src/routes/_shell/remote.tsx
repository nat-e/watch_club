import {createFileRoute, useNavigate, useRouter} from '@tanstack/react-router';
import {remotePlaybackQuery} from '@watchclub/core/playback-sessions/playback-session';
import {RemoteControl} from '@/components/playback-sessions/remote';

/** The Remote, which the TV bar and Play on TV open. */
export const Route = createFileRoute('/_shell/remote')({
  // Waits for the first answer, and for a new one when a change made the cached one old
  loader: ({context}) => context.queryClient.fetchQuery(remotePlaybackQuery),
  component: RemotePage,
});

function RemotePage() {
  const navigate = useNavigate();
  const router = useRouter();

  return (
    <RemoteControl
      onClose={() => {
        if (router.history.canGoBack()) {
          router.history.back();
        } else {
          void navigate({to: '/'});
        }
      }}
      onStopped={() => {
        void navigate({to: '/'});
      }}
      onWatchHere={(id, t) => {
        // Replaces the Remote, which then has nothing to control: Back leaves the Player for the page
        // before it
        void navigate({to: '/watch/$id', params: {id}, search: {t}, replace: true});
      }}
    />
  );
}
