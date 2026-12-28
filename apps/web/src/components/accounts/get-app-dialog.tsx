import {useMutation} from '@tanstack/react-query';
import {useNavigate, useRouter} from '@tanstack/react-router';
import {createAppSignInLinkMutation} from '@watchclub/core/accounts/app-sign-in-links';
import {QRCodeSVG} from 'qrcode.react';
import {useState} from 'react';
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
import {thisMobilePlatform} from '@/lib/mobile-platform';

/** The props of the dialog, which `useGetApp` gives. */
interface GetAppDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  /** The token of the User's App Sign-In Link, or undefined until it's created */
  token?: string;
  /** Whether the link couldn't be created */
  isFailed: boolean;
  /** Creates another link */
  onRetry: () => void;
}

/**
 * Returns the function that gets the User the mobile app, with a new App Sign-In Link each time: on a
 * phone or a tablet, it goes to the Get the app page, and on a computer, it opens `GetAppDialog`, to
 * which the caller gives `dialog`.
 */
export function useGetApp(): {getApp: () => void; dialog: GetAppDialogProps} {
  const {t} = useTranslation('web');
  const navigate = useNavigate();
  const [isOpen, setIsOpen] = useState(false);
  const createLink = useMutation({
    ...createAppSignInLinkMutation,
    // Fails at once when the device is offline, rather than waiting for the network unseen
    networkMode: 'always',
  });

  async function openPage() {
    let token: string;
    try {
      token = await createLink.mutateAsync();
    } catch {
      toast.error(t($ => $.web.getApp.failed));
      return;
    }
    await navigate({to: '/get-app', hash: `token=${token}`});
  }

  return {
    getApp: () => {
      if (thisMobilePlatform() === null) {
        createLink.mutate();
        setIsOpen(true);
      } else {
        void openPage();
      }
    },
    dialog: {
      open: isOpen,
      onOpenChange: setIsOpen,
      token: createLink.data,
      isFailed: createLink.isError,
      onRetry: () => {
        createLink.mutate();
      },
    },
  };
}

/**
 * The dialog with the QR code of the Get the app page, for the User to open it on their phone, signed in
 * as them, and the Instance's address, which they can type in the app instead.
 */
export function GetAppDialog({open, onOpenChange, token, isFailed, onRetry}: GetAppDialogProps) {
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
            {location.origin}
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
      value={new URL(href, location.origin).href}
      title={t($ => $.web.getApp.code)}
      // Dark on light, with the light margin around it that phones need to find it
      bgColor="#ffffff"
      fgColor="#000000"
      marginSize={4}
      className="size-full rounded-lg"
    />
  );
}
