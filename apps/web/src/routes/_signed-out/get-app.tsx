import {useSuspenseQuery} from '@tanstack/react-query';
import {createFileRoute, Link, useLocation, useRouter} from '@tanstack/react-router';
import {getInstanceOptions} from '@watchclub/api';
import {appDownloadUrl, openAppUrl} from '@watchclub/core/mobile-app/mobile-app';
import {DownloadIcon} from 'lucide-react';
import type {ReactNode} from 'react';
import {useTranslation} from 'react-i18next';
import {buttonVariants} from '@/components/ui/button';
import {Card, CardContent, CardDescription, CardHeader} from '@/components/ui/card';
import {thisMobilePlatform} from '@/lib/browser-name';
import {cn} from '@/lib/utils';

interface GetAppSearch {
  /** Whether the browser came back from opening the app, as it isn't installed */
  // biome-ignore lint/style/useNamingConvention: URL parameters are snake_case
  not_installed?: true;
}

/**
 * The Get the app page, which the QR code of `GetAppDialog` opens on the User's phone: how to install the
 * mobile app, then to open it signed in. The phone isn't signed in to the web app: the token of the
 * User's App Sign-In Link comes after the `#`, which browsers don't send to the server.
 */
export const Route = createFileRoute('/_signed-out/get-app')({
  validateSearch: (search): GetAppSearch => ({
    // biome-ignore lint/style/useNamingConvention: URL parameters are snake_case
    not_installed: search.not_installed === 'true' || search.not_installed === true || undefined,
  }),
  component: GetApp,
});

function GetApp() {
  const {data: instance} = useSuspenseQuery(getInstanceOptions());
  const platform = thisMobilePlatform();
  if (platform === null) {
    return <OpenOnPhone />;
  }

  const downloadUrl = appDownloadUrl(platform, instance.version);
  // The steps are Android's own: an iPhone needs others, even once its app is available
  return platform === 'android' && downloadUrl !== null ? (
    <AndroidSteps downloadUrl={downloadUrl} />
  ) : (
    <NotAvailable />
  );
}

/**
 * The two steps on Android: installing the app, then opening it, or typing the Instance's address in it.
 */
function AndroidSteps({downloadUrl}: {downloadUrl: string}) {
  const {t} = useTranslation('web');
  const {not_installed: isNotInstalled = false} = Route.useSearch();
  const hash = useLocation({select: location => location.hash});
  const token = new URLSearchParams(hash).get('token');

  return (
    <Card>
      <CardHeader>
        <h1 className="font-heading text-xl font-semibold">{t($ => $.web.getApp.title)}</h1>
      </CardHeader>
      <CardContent className="gap-6">
        {isNotInstalled && (
          <p
            role="alert"
            className="rounded-lg border border-warning-border bg-warning-subtle p-3 text-warning"
          >
            {t($ => $.web.getApp.notInstalled)}
          </p>
        )}
        <ol className="flex flex-col gap-8">
          <Step number={1} title={t($ => $.web.getApp.install)}>
            <p className="text-muted-foreground">{t($ => $.web.getApp.installDescription)}</p>
            <a href={downloadUrl} className={cn(buttonVariants({size: 'lg'}), 'w-full')}>
              <DownloadIcon />
              {t($ => $.web.getApp.download)}
            </a>
          </Step>
          <Step number={2} title={t($ => $.web.getApp.signIn)}>
            {token === null ? (
              <>
                <p className="text-muted-foreground">{t($ => $.web.getApp.typeAddress)}</p>
                <Address>{window.location.origin}</Address>
              </>
            ) : (
              <>
                <p className="text-muted-foreground">{t($ => $.web.getApp.signInDescription)}</p>
                <OpenAppLink token={token} />
              </>
            )}
          </Step>
        </ol>
        {/* For the browsers that can't open apps, such as those inside some QR code scanners */}
        {token !== null && (
          <div className="flex flex-col gap-2 border-t pt-6">
            <p className="text-muted-foreground">{t($ => $.web.getApp.typeAddressInstead)}</p>
            <Address>{window.location.origin}</Address>
          </div>
        )}
      </CardContent>
    </Card>
  );
}

/** A numbered step of the list, with its title and what to do. */
function Step({number, title, children}: {number: number; title: string; children: ReactNode}) {
  return (
    <li className="flex flex-col gap-3">
      <h2 className="flex items-center gap-3 font-heading text-base font-semibold">
        <span
          aria-hidden="true"
          className="flex size-7 shrink-0 items-center justify-center rounded-full bg-secondary text-sm"
        >
          {number}
        </span>
        {title}
      </h2>
      {children}
    </li>
  );
}

/** The link that opens the Android app, to sign in with the token of the User's App Sign-In Link. */
function OpenAppLink({token}: {token: string}) {
  const {t} = useTranslation('web');
  const router = useRouter();
  const {href} = router.buildLocation({
    to: '/get-app',
    // biome-ignore lint/style/useNamingConvention: URL parameters are snake_case
    search: {not_installed: true},
    hash: `token=${token}`,
  });
  const url = openAppUrl('android', {
    instanceUrl: window.location.origin,
    token,
    notInstalledUrl: new URL(href, window.location.origin).href,
  });
  return (
    <a href={url} className={cn(buttonVariants({variant: 'secondary', size: 'lg'}), 'w-full')}>
      {t($ => $.web.getApp.openApp)}
    </a>
  );
}

/** The page on an iPhone or an iPad, whose app isn't available yet. */
function NotAvailable() {
  const {t} = useTranslation('web');
  return (
    <Card>
      <CardHeader className="gap-3">
        <h1 className="font-heading text-xl font-semibold">{t($ => $.web.getApp.notAvailable)}</h1>
        <CardDescription>{t($ => $.web.getApp.notAvailableDescription)}</CardDescription>
      </CardHeader>
      <CardContent>
        <Link to="/" className={cn(buttonVariants(), 'w-full')}>
          {t($ => $.web.getApp.useBrowser)}
        </Link>
      </CardContent>
    </Card>
  );
}

/** The page on a computer, which says to open it on a phone. */
function OpenOnPhone() {
  const {t} = useTranslation('web');
  return (
    <Card>
      <CardHeader className="gap-3">
        <h1 className="font-heading text-xl font-semibold">{t($ => $.web.getApp.title)}</h1>
        <CardDescription>{t($ => $.web.getApp.openOnPhone)}</CardDescription>
      </CardHeader>
      <CardContent>
        <Address>{`${window.location.origin}${window.location.pathname}`}</Address>
      </CardContent>
    </Card>
  );
}

/** An address to type, whole, on as many lines as it takes. */
function Address({children}: {children: string}) {
  return (
    <p className="rounded-md border bg-muted p-3 text-center font-mono break-all [font-variant-ligatures:none] select-all">
      {children}
    </p>
  );
}
