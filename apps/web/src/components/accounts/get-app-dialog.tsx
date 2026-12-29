import {useMutation} from '@tanstack/react-query';
import {useNavigate, useRouter} from '@tanstack/react-router';
import {createAppSignInLinkMutation} from '@watchclub/api';
import {QRCodeSVG} from 'qrcode.react';
import {type ReactNode, useState} from 'react';
import {useTranslation} from 'react-i18next';
import {toast} from 'sonner';
import {Button} from '@/components/ui/button';
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog';
import {Skeleton} from '@/components/ui/skeleton';
import {thisMobilePlatform} from '@/lib/browser-name';

/**
 * Returns the function that gets the User the mobile app, and the dialog that it opens, which the caller
 * renders. On a computer, the dialog shows a QR code for the User's phone. On a phone or a tablet, it goes
 * to the Get the app page instead. Each time, a new App Sign-In Link replaces the last one.
 */
export function useGetApp(): {getApp: () => void; dialog: ReactNode} {
  const {t} = useTranslation('web');
  const navigate = useNavigate();
  const [isOpen, setIsOpen] = useState(false);
  const createLink = useMutation({
    ...createAppSignInLinkMutation(),
    // Fails at once when the device is offline, rather than waiting for the network unseen
    networkMode: 'always',
  });

  /** Creates a link, unless one is on its way, which the new one would cancel. */
  function createNewLink() {
    if (!createLink.isPending) {
      createLink.mutate({});
    }
  }

  async function openPageWithLink() {
    let token: string;
    try {
      ({token} = await createLink.mutateAsync({}));
    } catch {
      toast.error(t($ => $.web.getApp.linkFailed));
      return;
    }
    await navigate({to: '/get-app', hash: `token=${token}`});
  }

  function getApp() {
    switch (thisMobilePlatform()) {
      case 'android':
        // As for the dialog, another link would cancel the one on its way, which opens the page
        if (!createLink.isPending) {
          void openPageWithLink();
        }
        break;
      case 'ios':
        // Without a link, as the page only says that the app isn't available yet
        void navigate({to: '/get-app'});
        break;
      case null:
        createNewLink();
        setIsOpen(true);
        break;
    }
  }

  return {
    getApp,
    dialog: (
      <GetAppDialog
        open={isOpen}
        onOpenChange={setIsOpen}
        token={createLink.data?.token}
        isFailed={createLink.isError}
        onRetry={createNewLink}
      />
    ),
  };
}

/**
 * The dialog with the QR code of the Get the app page, for the User to open it on their phone, signed in
 * as them, and the Instance's address, which they can type in the app instead.
 */
function GetAppDialog({
  open,
  onOpenChange,
  token,
  isFailed,
  onRetry,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  /** The token of the User's App Sign-In Link, or undefined until it's created */
  token?: string;
  /** Whether the link couldn't be created */
  isFailed: boolean;
  /** Creates another link */
  onRetry: () => void;
}) {
  const {t} = useTranslation(['web', 'core']);
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{t($ => $.web.getApp.title)}</DialogTitle>
          <DialogDescription>{t($ => $.web.getApp.description)}</DialogDescription>
        </DialogHeader>
        {isFailed ? (
          <div role="alert" className="flex flex-col items-center gap-4 text-center">
            <p>{t($ => $.web.getApp.failed)}</p>
            <Button variant="secondary" onClick={onRetry}>
              {t($ => $.core.controls.tryAgain)}
            </Button>
          </div>
        ) : (
          <div className="flex flex-col items-center gap-3">
            <div className="size-56">
              {token === undefined ? (
                <Skeleton className="size-full rounded-lg" />
              ) : (
                <PageCode token={token} />
              )}
            </div>
            <p className="text-muted-foreground">{t($ => $.web.getApp.codeLifetime)}</p>
          </div>
        )}
        <div className="flex flex-col gap-1 border-t pt-4 text-center">
          <p className="text-xs text-muted-foreground">{t($ => $.web.getApp.address)}</p>
          <p className="font-mono break-all [font-variant-ligatures:none] select-all">
            {window.location.origin}
          </p>
        </div>
      </DialogContent>
    </Dialog>
  );
}

/** The QR code of the Get the app page, with the token of the User's App Sign-In Link. */
function PageCode({token}: {token: string}) {
  const {t} = useTranslation('web');
  const router = useRouter();
  const {href} = router.buildLocation({to: '/get-app', hash: `token=${token}`});
  return (
    <QRCodeSVG
      value={new URL(href, window.location.origin).href}
      title={t($ => $.web.getApp.code)}
      // Dark on light, with the light margin around it that phones need to find it
      bgColor="#ffffff"
      fgColor="#000000"
      marginSize={4}
      className="size-full rounded-lg"
    />
  );
}
