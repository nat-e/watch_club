import {useMutation} from '@tanstack/react-query';
import {checkAppSignInLink, isRequestFailure} from '@watchclub/api';
import {router, useLocalSearchParams} from 'expo-router';
import {useEffect} from 'react';
import {useTranslation} from 'react-i18next';
import {ActivityIndicator, View} from 'react-native';
import {StatusScreen} from '@/components/layouts/status-screen';
import {useAnnouncement} from '@/components/text';
import {checkInstance, type FoundInstance, type InstanceError, instanceUrl} from '@/instance-url';
import {goBackOrHome} from '@/navigation';
import {useSession, useSessionStore} from '@/session';

/** The Instance that a link signs in to, and the User that it signs in. */
interface LinkDestination extends FoundInstance {
  username: string;
}

/** The answer about a link, before the app signs in with it. */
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
  const params = useLocalSearchParams();
  // A link that repeats a parameter gives an array, and is refused as one without it
  const address = typeof params.address === 'string' ? params.address : '';
  const token = typeof params.token === 'string' ? params.token : '';
  // Another screen for another link, which can open while this one shows
  return <AppSignIn key={`${address} ${token}`} address={address} token={token} />;
}

/** The steps of signing in with a link: checking it, then using it once the User agrees. */
function AppSignIn({address, token}: {address: string; token: string}) {
  const sessionStore = useSessionStore();
  // A mutation rather than a query, whose answer signing in would forget with the last session's
  const linkCheck = useMutation({
    mutationFn: () => checkLink(address, token),
    throwOnError: true,
  });
  const signIn = useMutation({
    mutationFn: (instanceUrl: string) => sessionStore.signInWithLink(instanceUrl, token),
    // Here rather than once the screen sees the User, whom the app doesn't know when the Instance stops
    // answering
    onSuccess: outcome => {
      if (outcome === 'signedIn') {
        router.dismissTo('/');
      }
    },
  });

  const {mutate: check} = linkCheck;
  useEffect(() => {
    check();
  }, [check]);

  if (linkCheck.data === undefined) {
    return <Loading />;
  }
  if ('destination' in linkCheck.data) {
    const {destination} = linkCheck.data;
    return signIn.data === 'linkNoLongerWorks' ? (
      <LinkNoLongerWorks instanceUrl={destination.url} />
    ) : (
      <ConfirmSignIn
        destination={destination}
        onConfirm={() => {
          signIn.mutate(destination.url);
        }}
        isSigningIn={signIn.isPending}
        isFailed={signIn.isError}
      />
    );
  }
  if (linkCheck.data.error === 'linkNoLongerWorks') {
    return <LinkNoLongerWorks instanceUrl={linkCheck.data.instanceUrl} />;
  }
  return (
    <CannotUseInstance
      error={linkCheck.data.error}
      address={address}
      onRetry={() => {
        check();
      }}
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
    const {data} = await checkAppSignInLink({
      baseUrl: instance.url,
      body: {token},
      throwOnError: true,
    });
    return data.username === null
      ? {error: 'linkNoLongerWorks', instanceUrl: instance.url}
      : {destination: {...instance, username: data.username}};
  } catch (error) {
    if (isRequestFailure(error)) {
      return {error: 'unreachable'};
    }
    throw error;
  }
}

/**
 * The question before signing in, with all that the User agrees to: the Instance, its whole address, their
 * username, and that it replaces the current session. When they're already signed in there, it goes to Home.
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
      router.dismissTo('/');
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

/** The message that the link no longer works. A User who's signed out can sign in there with a password. */
function LinkNoLongerWorks({instanceUrl}: {instanceUrl: string}) {
  const {t} = useTranslation(['mobile', 'core']);
  const {session} = useSession();
  const cancel = {label: t($ => $.core.controls.cancel), onPress: goBackOrHome};
  const close = {label: t($ => $.core.controls.close), onPress: goBackOrHome};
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
      actions={session.token === null ? [signInWithPassword, cancel] : [close]}
    />
  );
}

/** The reason the app can't use the Instance of the link, with a way to try again when it can change. */
function CannotUseInstance({
  error,
  address,
  onRetry,
}: {
  error: InstanceError;
  address: string;
  onRetry: () => void;
}) {
  const {t} = useTranslation(['mobile', 'core']);
  const descriptions: Record<InstanceError, string> = {
    invalidAddress: t($ => $.mobile.openLink.invalidAddress),
    unreachable: t($ => $.mobile.openLink.unreachable),
    needsSetup: t($ => $.mobile.signIn.needsSetup),
  };
  const tryAgain = {label: t($ => $.core.controls.tryAgain), onPress: onRetry};
  const cancel = {label: t($ => $.core.controls.cancel), onPress: goBackOrHome};
  const close = {label: t($ => $.core.controls.close), onPress: goBackOrHome};
  // The one it contacted, or the link's own when that isn't an address
  const shownAddress = instanceUrl(address) ?? address;
  return (
    <StatusScreen
      title={t($ => $.mobile.openLink.cannotSignIn)}
      details={
        shownAddress === '' ? [] : [{label: t($ => $.mobile.openLink.address), value: shownAddress}]
      }
      description={descriptions[error]}
      actions={error === 'invalidAddress' ? [close] : [tryAgain, cancel]}
    />
  );
}

/** The spinner while the app checks the link, or goes to Home. */
function Loading() {
  const {t} = useTranslation('core');
  return (
    <View className="flex-1 items-center justify-center">
      <ActivityIndicator accessibilityLabel={t($ => $.core.contents.loading)} />
    </View>
  );
}
