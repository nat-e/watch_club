import type {MediaFile} from '@watchclub/api';
import {cn} from 'cn';
import {FileQuestionIcon} from 'lucide-react';
import {Poster} from '@/components/contents/poster';

/**
 * The poster of a Media File's Content, or a question mark when it's Unmatched. `className` sets
 * its width, and `width` says the widest it shows, in pixels.
 */
export function MediaFilePoster({
  mediaFile,
  width,
  className,
}: {
  mediaFile: MediaFile;
  width: number;
  className: string;
}) {
  if (mediaFile.content) {
    return (
      <Poster
        image={mediaFile.content.poster}
        width={width}
        className={cn('rounded-md', className)}
      />
    );
  }
  return (
    <div
      className={cn(
        'flex aspect-2/3 shrink-0 items-center justify-center rounded-md bg-accent text-muted-foreground',
        className,
      )}
    >
      <FileQuestionIcon className="size-4" />
    </div>
  );
}
