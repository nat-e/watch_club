import {Slider, TimeSlider} from '@videojs/react';
import {SKIP_SECONDS} from '@watchclub/core/playback/player';
import {useThumbnails} from '@watchclub/core/playback/thumbnails';
import {useEffect, useEffectEvent, useState} from 'react';

/**
 * The Player's seek bar: displays progress and buffered range, scrubs smoothly while dragging,
 * and shows the Thumbnail and the timestamp under the pointer.
 */
export function SeekBar({
  mediaFileId,
  onInteractingChange,
}: {
  mediaFileId: string;
  /** Takes whether the User points at the bar or drags it, and false once the bar is gone */
  onInteractingChange: (isInteracting: boolean) => void;
}) {
  const thumbnails = useThumbnails(mediaFileId);
  const [isPointing, setIsPointing] = useState(false);
  const [isDragging, setIsDragging] = useState(false);
  const isInteracting = isPointing || isDragging;

  const reportInteracting = useEffectEvent((isInteractingNow: boolean) => {
    onInteractingChange(isInteractingNow);
  });
  useEffect(() => {
    if (!isInteracting) {
      return;
    }
    reportInteracting(true);
    return () => {
      reportInteracting(false);
    };
  }, [isInteracting]);

  // Each seek makes the server encode a new segment, so changeThrottle uses the largest browser
  // timer delay (2^31 - 1 ms) to keep a drag to at most two seeks — on press and on release —
  // while the fill and thumb follow the pointer continuously.
  return (
    <TimeSlider.Root
      onPointerEnter={() => {
        setIsPointing(true);
      }}
      onPointerLeave={() => {
        setIsPointing(false);
      }}
      onDragStart={() => {
        setIsDragging(true);
      }}
      onDragEnd={() => {
        setIsDragging(false);
      }}
      step={SKIP_SECONDS}
      changeThrottle={2147483647}
      className="group/timeline relative flex h-10 w-full cursor-pointer touch-none items-center outline-none"
    >
      <TimeSlider.Track className="relative block h-[5px] w-full rounded-full bg-white/20">
        <TimeSlider.Buffer className="absolute inset-y-0 left-0 block w-(--media-slider-buffer) rounded-full bg-white/40" />
        <TimeSlider.Fill className="absolute inset-y-0 left-0 block w-(--media-slider-fill) rounded-full bg-primary data-dragging:w-(--media-slider-pointer)" />
      </TimeSlider.Track>

      <TimeSlider.Thumb className="absolute left-(--media-slider-fill) block size-4 -translate-x-1/2 rounded-full bg-white opacity-90 shadow-overlay ring-white/40 outline-none transition-transform group-hover/timeline:scale-125 focus-visible:ring-2 focus-visible:ring-white/80 data-dragging:left-(--media-slider-pointer) data-dragging:scale-125 data-dragging:ring-4" />

      <TimeSlider.Preview className="pointer-events-none absolute bottom-full mb-3 flex flex-col items-center gap-tight opacity-0 transition-opacity duration-200 data-dragging:opacity-100 data-pointing:opacity-100">
        {thumbnails.length > 0 && (
          <Slider.Thumbnail.Root
            thumbnails={thumbnails}
            className="max-h-60 max-w-60 rounded-control bg-black shadow-overlay ring-1 ring-white/20"
          >
            <Slider.Thumbnail.Image className="block" />
          </Slider.Thumbnail.Root>
        )}
        <TimeSlider.Value
          type="pointer"
          className="rounded-md bg-black/80 px-related py-tight text-xs text-white tabular-nums"
        />
      </TimeSlider.Preview>
    </TimeSlider.Root>
  );
}
