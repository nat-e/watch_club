import {createFileRoute, redirect, useNavigate, useRouter} from '@tanstack/react-router';
import {currentUserQuery} from '@watchclub/core/accounts/current-user';
import {Player} from '@/components/playback/player';

/** The Player's page, which fills the window: no sidebar, no bar. */
export const Route = createFileRoute('/watch/$id')({
  beforeLoad: async ({context, location}) => {
    const user = await context.queryClient.ensureQueryData(currentUserQuery);
    if (!user) {
      // biome-ignore lint/style/useNamingConvention: URL parameters are snake_case
      throw redirect({to: '/sign-in', search: {return_to: location.href}});
    }
  },
  // No loader: the Player plays the Media File once it opens, which a loader would do again
  component: Watch,
});

function Watch() {
  const {id: mediaFileId} = Route.useParams();
  const navigate = useNavigate();
  const router = useRouter();

  return (
    <Player
      mediaFileId={mediaFileId}
      onOpenMediaFile={id => {
        // Replaces the Player's page: Back then leaves the Player rather than walking the Episodes
        void navigate({to: '/watch/$id', params: {id}, replace: true});
      }}
      onClose={() => {
        if (router.history.canGoBack()) {
          router.history.back();
        } else {
          void navigate({to: '/'});
        }
      }}
    />
  );
}
