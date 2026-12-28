import type {BookFile, KindleAction, ReadBook} from '@watchclub/core/kindles/read-book';
import {CheckIcon, FileDownIcon, LoaderCircleIcon, SendIcon, TabletIcon} from 'lucide-react';
import {Trans, useTranslation} from 'react-i18next';
import {SenderAddress} from '@/components/kindles/sender-address';
import {FileSummary} from '@/components/library/file-summary';
import {Button, buttonVariants} from '@/components/ui/button';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import {browserAmazonStore} from '@/lib/amazon-store';

/** The files of a Book, once they load, each to send to a Kindle or to download. */
export function BookFiles({readBook}: {readBook: Exclude<ReadBook, {status: 'connecting'}>}) {
  const {t} = useTranslation('core');
  switch (readBook.status) {
    case 'loading':
      return (
        <LoaderCircleIcon
          role="status"
          aria-label={t($ => $.core.contents.loading)}
          className="mx-auto my-6 text-muted-foreground motion-safe:animate-spin"
        />
      );
    case 'failed':
      return (
        <div role="alert" className="flex flex-col items-start gap-4">
          <p>{readBook.message}</p>
          <Button variant="secondary" onClick={readBook.retry}>
            {t($ => $.core.controls.tryAgain)}
          </Button>
        </div>
      );
    case 'files':
      return (
        <>
          <ul className="flex flex-col gap-related">
            {readBook.files.map(file => (
              <BookFileItem key={file.mediaFileId} file={file} />
            ))}
          </ul>
          {readBook.sentFrom !== null && <SentNote senderAddress={readBook.sentFrom} />}
        </>
      );
  }
}

/** A file with its actions, the main one in pink, and why it can't be sent or wasn't. */
function BookFileItem({file}: {file: BookFile}) {
  const {t} = useTranslation('core');
  const {kindleAction, kindleRefusal} = file;
  return (
    <li className="flex flex-col gap-3 rounded-control border px-4 py-3">
      <FileSummary details={file} partNames={file.partNames} />
      <div className="flex flex-wrap gap-2">
        {kindleAction !== null && <SendButton action={kindleAction} />}
        <a
          href={file.url}
          download
          className={buttonVariants({
            variant: kindleAction === null ? 'default' : 'secondary',
            className: 'flex-1 px-2!',
          })}
        >
          <FileDownIcon />
          {t($ => $.core.downloads.download)}
        </a>
      </div>
      {kindleRefusal !== null && <p className="text-xs text-muted-foreground">{kindleRefusal}</p>}
      {kindleAction !== null && kindleAction.failure !== null && (
        <p role="alert" className="text-sm text-destructive">
          {kindleAction.failure}
        </p>
      )}
    </li>
  );
}

/** Send to Kindle, which opens a menu when the User has several. */
function SendButton({action}: {action: KindleAction}) {
  const {press} = action;
  const button = (
    <Button
      className="flex-1 px-2!"
      aria-busy={action.status === 'sending'}
      onClick={press?.kind === 'send' ? press.send : undefined}
    >
      <SendingIcon status={action.status} />
      {action.label}
    </Button>
  );
  if (press?.kind !== 'choose') {
    return button;
  }
  return (
    <DropdownMenu>
      <DropdownMenuTrigger render={button} />
      <DropdownMenuContent align="start" className="w-auto">
        {press.kindles.map(kindle => (
          <DropdownMenuItem key={kindle.id} onClick={kindle.send}>
            <TabletIcon />
            {kindle.name}
          </DropdownMenuItem>
        ))}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

function SendingIcon({status}: {status: KindleAction['status']}) {
  switch (status) {
    case 'ready':
      return <SendIcon />;
    case 'sending':
      return <LoaderCircleIcon className="motion-safe:animate-spin" />;
    case 'sent':
      return <CheckIcon />;
  }
}

/** What to expect once a Book is sent. Amazon never tells, so it says what to check when nothing comes. */
function SentNote({senderAddress}: {senderAddress: string}) {
  const {t} = useTranslation('core');
  return (
    <div role="status" className="flex flex-col gap-3">
      <p className="text-muted-foreground">
        <Trans
          t={t}
          i18nKey={$ => $.core.kindles.sentNote}
          components={{
            store: (
              // biome-ignore lint/a11y/useAnchorContent: the translation has its text
              <a
                href={browserAmazonStore().kindleSettingsUrl}
                target="_blank"
                rel="noopener noreferrer"
                className="text-foreground underline underline-offset-3"
              />
            ),
          }}
        />
      </p>
      <SenderAddress address={senderAddress} />
    </div>
  );
}
