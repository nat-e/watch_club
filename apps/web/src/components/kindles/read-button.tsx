import {type ReactNode, useState} from 'react';
import {ReadBook} from '@/components/kindles/read-book';
import {Dialog, DialogContent} from '@/components/ui/dialog';

/**
 * Whatever opens the files of a Book when pressed: `render` draws it, such as a button or an icon.
 * The pop-up sends them to a Kindle, or downloads them.
 */
export function ReadButton({
  mediaId,
  title,
  render,
}: {
  /** The Book's Ebook */
  mediaId: string;
  /** The Book's title, which the pop-up has */
  title: string;
  render: (press: () => void) => ReactNode;
}) {
  const [isOpen, setIsOpen] = useState(false);
  return (
    <>
      {render(() => {
        setIsOpen(true);
      })}
      <Dialog open={isOpen} onOpenChange={setIsOpen}>
        <DialogContent className="max-h-[calc(100svh-2rem)] grid-cols-1 gap-4 overflow-y-auto">
          <ReadBook mediaId={mediaId} title={title} />
        </DialogContent>
      </Dialog>
    </>
  );
}
