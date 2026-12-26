import {
  type DownloadPress,
  useDownloadChoice,
  useDownloadPress,
} from '@watchclub/core/library/downloads';
import {DownloadIcon} from 'lucide-react';
import {type ReactNode, useState} from 'react';
import {useTranslation} from 'react-i18next';
import {toast} from 'sonner';
import {VideoFileSummary} from '@/components/library/video-file-summary';
import {Dialog, DialogContent, DialogHeader, DialogTitle} from '@/components/ui/dialog';

/**
 * Whatever downloads a Media when pressed: `render` draws it, such as a round action or an icon. A
 * press downloads its file or, when the Media has several, opens a pop-up that lists them.
 */
export function DownloadButton({
  mediaId,
  render,
}: {
  mediaId: string;
  render: (press: DownloadPress) => ReactNode;
}) {
  // The Media whose files the pop-up lists, or null while it's closed
  const [choosingMediaId, setChoosingMediaId] = useState<string | null>(null);
  const press = useDownloadPress(mediaId, {
    startDownload,
    chooseFile: setChoosingMediaId,
    onFailed: message => {
      toast.error(message);
    },
  });

  return (
    <>
      {render(press)}
      <Dialog
        open={choosingMediaId !== null}
        onOpenChange={isOpen => {
          if (!isOpen) {
            setChoosingMediaId(null);
          }
        }}
      >
        <DialogContent className="gap-4">
          {choosingMediaId !== null && <DownloadPicker mediaId={choosingMediaId} />}
        </DialogContent>
      </Dialog>
    </>
  );
}

/** Has the browser download the file. As a link's download, an error never replaces the page. */
function startDownload(url: string): void {
  const link = document.createElement('a');
  link.href = url;
  link.download = '';
  link.click();
}

/**
 * The files to download, each as a link that leaves the pop-up open, so that the User can take
 * several. They're there as the pop-up opens, with the answer to the press: unlike the mobile app's
 * sheet, nothing opens it without them.
 */
function DownloadPicker({mediaId}: {mediaId: string}) {
  const {t} = useTranslation('core');
  const choice = useDownloadChoice(mediaId);
  if (choice.status !== 'ready') {
    return null;
  }

  return (
    <>
      <DialogHeader className="pr-8">
        <DialogTitle>{t($ => $.core.downloads.chooseFile)}</DialogTitle>
      </DialogHeader>
      {/* Scrolls on its own, so that the title stays in view, with room for the focus ring */}
      <ul className="-m-1 flex max-h-[60svh] flex-col gap-related overflow-y-auto p-1">
        {choice.options.map(option => (
          <li key={option.mediaFileId}>
            <a
              href={option.url}
              download
              className="flex items-center gap-3 rounded-control border px-4 py-3 outline-none hover:bg-accent focus-visible:border-ring focus-visible:ring-2 focus-visible:ring-ring active:bg-pressed"
            >
              <DownloadIcon className="size-4 shrink-0 text-muted-foreground" />
              <VideoFileSummary details={option} partNames={option.partNames} />
            </a>
          </li>
        ))}
      </ul>
    </>
  );
}
