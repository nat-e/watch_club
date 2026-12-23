import {createFileRoute, useNavigate, useRouter} from '@tanstack/react-router';
import {tvPlaybackQuery} from '@watchclub/core/playback-sessions/playback-session';
import {RemoteControl} from '@/components/playback-sessions/remote';

/** The Remote, which the TV bar and Play on TV open. */
export const Route = createFileRoute('/_shell/remote')({
  loader: ({context}) => context.queryClient.ensureQueryData(tvPlaybackQuery),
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
    />
  );
}
