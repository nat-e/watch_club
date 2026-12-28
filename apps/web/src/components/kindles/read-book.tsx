import {useReadBook} from '@watchclub/core/kindles/read-book';
import {ArrowLeftIcon} from 'lucide-react';
import {useTranslation} from 'react-i18next';
import {BookFiles} from '@/components/kindles/book-files';
import {KindleSetup} from '@/components/kindles/kindle-setup';
import {Button} from '@/components/ui/button';
import {DialogHeader, DialogTitle} from '@/components/ui/dialog';

/**
 * The content of the pop-up of Read: the Book's files, each to send to a Kindle or to download, or
 * how to connect a Kindle, once the User sends a file without having one.
 */
export function ReadBook({mediaId, title}: {mediaId: string; title: string}) {
  const {t} = useTranslation('core');
  const readBook = useReadBook(mediaId);

  if (readBook.status === 'connecting') {
    return (
      <>
        <DialogHeader className="flex-row items-center gap-2 pr-8">
          <Button
            variant="ghost"
            size="icon-sm"
            aria-label={t($ => $.core.controls.back)}
            className="-my-2 -ml-2"
            // The button that opened this step is gone, with the keyboard's focus
            autoFocus
            onClick={readBook.goBack}
          >
            <ArrowLeftIcon />
          </Button>
          <DialogTitle>{t($ => $.core.kindles.connectTitle)}</DialogTitle>
        </DialogHeader>
        <KindleSetup
          senderAddress={readBook.senderAddress}
          submitLabel={t($ => $.core.kindles.connectAndSend)}
          onConnected={readBook.sendTo}
        />
      </>
    );
  }
  return (
    <>
      <DialogHeader className="pr-8">
        <DialogTitle className="leading-snug">{title}</DialogTitle>
      </DialogHeader>
      <BookFiles readBook={readBook} />
    </>
  );
}
