import type {VideoFileDetails} from '@watchclub/core/library/video-details';

/** The details that tell a video from the others, in a pop-up's row: a Version or a download. */
export function VideoFileSummary({
  details,
  partNames = '',
}: {
  details: VideoFileDetails;
  /** The Parts it holds, such as "Prelims", or empty when they don't tell it from the others */
  partNames?: string;
}) {
  const {name, size, audioLanguages, fileName} = details;
  return (
    <span className="flex min-w-0 flex-1 flex-col">
      <span className="flex items-baseline justify-between gap-2">
        <span className="font-semibold">{name}</span>
        <span className="text-sm text-muted-foreground tabular-nums">{size}</span>
      </span>
      {partNames !== '' && <span className="text-sm font-semibold">{partNames}</span>}
      {audioLanguages !== '' && <span className="text-sm">{audioLanguages}</span>}
      <span className="text-xs wrap-anywhere text-muted-foreground">{fileName}</span>
    </span>
  );
}
