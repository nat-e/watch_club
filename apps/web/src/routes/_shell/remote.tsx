import {createFileRoute, useNavigate, useRouter} from '@tanstack/react-router';
import {playbackSessionQuery} from '@watchclub/core/playback-sessions/playback-session';
import {RemoteControl} from '@/components/playback-sessions/remote';

/** The Remote, which the bar opens, and Play when it plays on another Screen. */
export const Route = createFileRoute('/_shell/remote')({
  // Waits for the first answer, and for a new one when a change made the cached one old
  loader: ({context}) => context.queryClient.fetchQuery(playbackSessionQuery),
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
      onWatchHere={id => {
        // Replaces the Remote, which then has nothing to control: Back leaves the Player for the page
        // before it
        // biome-ignore lint/style/useNamingConvention: URL parameters are snake_case
        const search = {take_over: true} as const;
        void navigate({to: '/watch/$id', params: {id}, search, replace: true});
      }}
    />
  );
}
