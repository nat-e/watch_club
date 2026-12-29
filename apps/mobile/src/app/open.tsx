import {useMutation, useQuery} from '@tanstack/react-query';
import {hasCode, isRequestFailure} from '@watchclub/api';
import {appSignInLinkUsername} from '@watchclub/core/accounts/app-sign-in-links';
import {router, useLocalSearchParams} from 'expo-router';
import {useEffect} from 'react';
import {useTranslation} from 'react-i18next';
import {ActivityIndicator, View} from 'react-native';
import {StatusScreen} from '@/components/layouts/status-screen';
import {useAnnouncement} from '@/components/text';
import {checkInstance, type FoundInstance, type InstanceError} from '@/instance-url';
import {goBackOrHome, goToHome} from '@/navigation';
import {useSession, useSessionStore} from '@/session';

/** Where a link signs in, and as who. */
interface LinkDestination extends FoundInstance {
  username: string;
}

/** What the app learns of a link before it signs in with it. */
type LinkCheck =
  | {destination: LinkDestination}
  | {error: InstanceError}
  | {error: 'linkNoLongerWorks'; instanceUrl: string};

/**
 * The screen that an App Sign-In Link opens, wherever the User is in the app: see `openAppUrl` in
 * `packages/core`, which writes the link. It shows where the link signs in, and as who, and only signs in
 * once the User agrees, as anyone can send them a link.
 */
export default function OpenLink() {
  const {address = '', token = ''} = useLocalSearchParams<{address?: string; token?: string}>();
  // Another screen for another link, which can open while this one shows
  return <AppSignIn key={`${address} ${token}`} address={address} token={token} />;
}

/** The steps of signing in with a link: checking it, then using it once the User agrees. */
function AppSignIn({address, token}: {address: string; token: string}) {
  const sessionStore = useSessionStore();
  const signIn = useMutation({
    mutationFn: ({url}: LinkDestination) => sessionStore.signInWithLink(url, token),
  });
  const linkCheck = useQuery({
    queryKey: ['app-sign-in-link', address, token],
    queryFn: () => checkLink(address, token),
    // Signing in uses the link, and forgets the answers, such as this one
    enabled: signIn.isIdle,
    staleTime: Number.POSITIVE_INFINITY,
    gcTime: 0,
    throwOnError: true,
  });

  let check = linkCheck.data;
  if (signIn.variables !== undefined) {
    check = hasCode(signIn.error, 'link_no_longer_works')
      ? {error: 'linkNoLongerWorks', instanceUrl: signIn.variables.url}
      : {destination: signIn.variables};
  }

  if (check === undefined) {
    return <Loading />;
  }
  if ('destination' in check) {
    const {destination} = check;
    return (
      <ConfirmSignIn
        destination={destination}
        onConfirm={() => {
          signIn.mutate(destination);
        }}
        isSigningIn={signIn.isPending}
        isFailed={signIn.isError}
      />
    );
  }
  if (check.error === 'linkNoLongerWorks') {
    return <LinkNoLongerWorks instanceUrl={check.instanceUrl} />;
  }
  return (
    <CannotUseInstance
      error={check.error}
      address={address}
      onRetry={() => {
        void linkCheck.refetch();
      }}
      isRetrying={linkCheck.isFetching}
    />
  );
}

/**
 * Returns where the link signs in, and as who, or why it can't: the app can't use the Instance, or the link
 * no longer works. Doesn't use the link.
 */
async function checkLink(address: string, token: string): Promise<LinkCheck> {
  const instance = await checkInstance(address);
  if ('error' in instance) {
    return instance;
  }
  try {
    const username = await appSignInLinkUsername(instance.url, token);
    return username === null
      ? {error: 'linkNoLongerWorks', instanceUrl: instance.url}
      : {destination: {...instance, username}};
  } catch (error) {
    if (isRequestFailure(error)) {
      return {error: 'unreachable'};
    }
    throw error;
  }
}

/**
 * What the User agrees to before signing in: the Instance, its whole address, their username, and that it
 * replaces the current session. Once they're signed in there, or when they already are, it goes to Home.
 */
function ConfirmSignIn({
  destination,
  onConfirm,
  isSigningIn,
  isFailed,
}: {
  destination: LinkDestination;
  onConfirm: () => void;
  isSigningIn: boolean;
  isFailed: boolean;
}) {
  const {t} = useTranslation(['mobile', 'core']);
  const {url, name, username} = destination;
  const {session, user} = useSession();
  const isSignedIn = session.instanceUrl === url && user?.username === username;
  useEffect(() => {
    if (isSignedIn) {
      goToHome();
    }
  }, [isSignedIn]);

  const failure = isFailed ? t($ => $.mobile.openLink.signInFailed) : undefined;
  useAnnouncement(failure);
  // Without a username while the app can't reach the Instance to know it
  let consequence: string | undefined;
  if (session.instanceUrl !== null && session.token !== null) {
    consequence =
      user === null
        ? t($ => $.mobile.openLink.replacesUnknownAccount, {address: session.instanceUrl})
        : t($ => $.mobile.openLink.replacesAccount, {
            username: user.username,
            address: session.instanceUrl,
          });
  }

  if (isSignedIn) {
    return <Loading />;
  }
  return (
    <StatusScreen
      title={t($ => $.mobile.openLink.signInTo, {name})}
      details={[
        {label: t($ => $.mobile.openLink.address), value: url},
        {label: t($ => $.core.user.username), value: username},
      ]}
      description={failure ?? consequence}
      actions={[
        {label: t($ => $.core.signIn.submit), onPress: onConfirm, disabled: isSigningIn},
        {label: t($ => $.core.controls.cancel), onPress: goBackOrHome, disabled: isSigningIn},
      ]}
    />
  );
}

/** Says that the link no longer works, and lets a User who's signed out sign in there with a password. */
function LinkNoLongerWorks({instanceUrl}: {instanceUrl: string}) {
  const {t} = useTranslation(['mobile', 'core']);
  const {session} = useSession();
  const cancel = {label: t($ => $.core.controls.cancel), onPress: goBackOrHome};
  const signInWithPassword = {
    label: t($ => $.mobile.openLink.signInWithPassword),
    onPress: () => {
      router.dismissTo({pathname: '/sign-in', params: {address: instanceUrl}});
    },
  };
  return (
    <StatusScreen
      title={t($ => $.mobile.openLink.linkNoLongerWorks)}
      description={t($ => $.mobile.openLink.openNewLink)}
      actions={session.token === null ? [signInWithPassword, cancel] : [cancel]}
    />
  );
}

/** Says why the app can't use the Instance of the link, and lets the User try again when it can change. */
function CannotUseInstance({
  error,
  address,
  onRetry,
  isRetrying,
}: {
  error: InstanceError;
  address: string;
  onRetry: () => void;
  isRetrying: boolean;
}) {
  const {t} = useTranslation(['mobile', 'core']);
  const descriptions: Record<InstanceError, string> = {
    invalidAddress: t($ => $.mobile.openLink.invalidAddress),
    unreachable: t($ => $.mobile.signIn.unreachable),
    needsSetup: t($ => $.mobile.signIn.needsSetup),
  };
  const tryAgain = {
    label: t($ => $.core.controls.tryAgain),
    onPress: onRetry,
    disabled: isRetrying,
  };
  const cancel = {label: t($ => $.core.controls.cancel), onPress: goBackOrHome};
  return (
    <StatusScreen
      title={t($ => $.mobile.openLink.cannotSignIn)}
      details={address === '' ? [] : [{label: t($ => $.mobile.openLink.address), value: address}]}
      description={descriptions[error]}
      actions={error === 'invalidAddress' ? [cancel] : [tryAgain, cancel]}
    />
  );
}

function Loading() {
  const {t} = useTranslation('core');
  return (
    <View className="flex-1 items-center justify-center">
      <ActivityIndicator accessibilityLabel={t($ => $.core.contents.loading)} />
    </View>
  );
}
