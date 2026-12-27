import {createFileRoute, redirect, useNavigate, useRouter} from '@tanstack/react-router';
import {currentUserQuery} from '@watchclub/core/accounts/current-user';
import {parsePosition} from '@watchclub/core/playback/player';
import {useEffect} from 'react';
import {Player} from '@/components/playback/player';

/** The parameters of the Player's address. */
interface WatchSearch {
  /** The second to start at, such as a Problem Report's, rather than where the User stopped */
  t?: number;
  /** Whether to play here even when another Screen is connected, as Watch here does */
  // biome-ignore lint/style/useNamingConvention: URL parameters are snake_case
  take_over?: true;
}

/** The Player's page, which fills the window: no sidebar, no bar. */
export const Route = createFileRoute('/watch/$id')({
  validateSearch: (search): WatchSearch => ({
    t: parsePosition(search.t),
    // biome-ignore lint/style/useNamingConvention: URL parameters are snake_case
    take_over: String(search.take_over) === 'true' ? true : undefined,
  }),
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
  const {t: startAt, take_over: takesOver} = Route.useSearch();
  const navigate = useNavigate();
  const router = useRouter();

  // Only for the press that opened it: a reload mustn't take the video back from another Screen
  useEffect(() => {
    if (takesOver) {
      void navigate({to: '.', search: {t: startAt}, replace: true});
    }
  }, [takesOver, startAt, navigate]);

  return (
    <Player
      mediaFileId={mediaFileId}
      startAt={startAt}
      takesOver={takesOver}
      onOpenMediaFile={id => {
        // Replaces the Player's page: Back then leaves the Player rather than walking the Episodes.
        // Without the parameters, which are for the last one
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
