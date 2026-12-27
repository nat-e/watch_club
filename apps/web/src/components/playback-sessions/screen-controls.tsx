/** The controls of what the Screen plays, which the Remote and the Screen bar lay out. */
import {Slider} from '@base-ui/react/slider';
import type {Image} from '@watchclub/api';
import {formatPosition, SKIP_SECONDS} from '@watchclub/core/playback/player';
import {type Thumbnail, thumbnailAt} from '@watchclub/core/playback/thumbnails';
import type {Remote} from '@watchclub/core/playback-sessions/remote';
import {cn} from 'cn';
import {PauseIcon, PlayIcon, RotateCcwIcon, RotateCwIcon} from 'lucide-react';
import {useTranslation} from 'react-i18next';
import {SizedImage} from '@/components/contents/sized-image';
import {ThumbnailPicture} from '@/components/playback/thumbnail';
import {Button} from '@/components/ui/button';

/**
 * Back 10 seconds, Play or Pause, and Forward 10 seconds. The large ones, the Remote's, show the 10
 * in their arrows.
 */
export function TransportButtons({
  remote,
  size,
  skipClassName,
}: {
  remote: Remote;
  size: 'default' | 'large';
  /** The classes of Back and Forward, which the Screen bar only has room for once it's wide */
  skipClassName?: string;
}) {
  const {t} = useTranslation('core');
  const {isPaused, playOrPause} = remote;
  const label = isPaused ? t($ => $.core.player.play) : t($ => $.core.player.pause);
  const isLarge = size === 'large';

  return (
    <>
      <SkipButton remote={remote} direction="back" isLarge={isLarge} className={skipClassName} />
      <Button
        variant={isLarge ? 'default' : 'ghost'}
        size={isLarge ? 'icon-lg' : 'icon'}
        aria-label={label}
        title={label}
        onClick={playOrPause}
        className="rounded-full!"
      >
        {isPaused ? <PlayIcon className="fill-current" /> : <PauseIcon className="fill-current" />}
      </Button>
      <SkipButton remote={remote} direction="forward" isLarge={isLarge} className={skipClassName} />
    </>
  );
}

function SkipButton({
  remote,
  direction,
  isLarge,
  className,
}: {
  remote: Remote;
  direction: 'back' | 'forward';
  isLarge: boolean;
  className?: string;
}) {
  const {t} = useTranslation('core');
  const isBack = direction === 'back';
  const label = isBack
    ? t($ => $.core.player.backSeconds, {seconds: SKIP_SECONDS})
    : t($ => $.core.player.forwardSeconds, {seconds: SKIP_SECONDS});

  return (
    <Button
      variant="ghost"
      size={isLarge ? 'icon-lg' : 'icon'}
      aria-label={label}
      title={label}
      onClick={() => {
        remote.skip(isBack ? -SKIP_SECONDS : SKIP_SECONDS);
      }}
      className={cn(
        'relative rounded-full! text-foreground',
        isLarge && '[&_svg]:size-icon-xl!',
        className,
      )}
    >
      {isBack ? <RotateCcwIcon /> : <RotateCwIcon />}
      {isLarge && <span className="absolute text-xs">{SKIP_SECONDS}</span>}
    </Button>
  );
}

/**
 * The seek bar, with the time played and the time left: under it when `stacked`, as the Remote has
 * it, and at its ends when `inline`. A drag only moves the Screen once it ends: its parent keeps where it
 * is meanwhile, for the picture to show the scene there.
 */
export function SeekBar({
  remote,
  draggedTo,
  onDrag,
  layout,
  className,
}: {
  remote: Remote;
  /** The position the User drags to, in seconds, or null while they don't */
  draggedTo: number | null;
  onDrag: (seconds: number | null) => void;
  layout: 'stacked' | 'inline';
  className?: string;
}) {
  const {t} = useTranslation('core');
  const {positionSeconds, durationSeconds, seek} = remote;
  const shownSeconds = draggedTo ?? positionSeconds;
  const elapsed = formatPosition(shownSeconds);
  const isInline = layout === 'inline';

  return (
    <Slider.Root
      value={shownSeconds}
      max={durationSeconds}
      onValueChange={seconds => {
        onDrag(seconds);
      }}
      onValueCommitted={seconds => {
        onDrag(null);
        seek(seconds);
      }}
      className={cn(
        'grid text-xs text-muted-foreground tabular-nums',
        isInline ? 'grid-cols-[auto_1fr_auto] items-center gap-related' : 'grid-cols-2',
        className,
      )}
    >
      <span className={cn(!isInline && 'row-start-2')}>{elapsed}</span>
      <Slider.Control
        className={cn(
          'flex cursor-pointer touch-none items-center',
          isInline ? 'h-4' : 'col-span-2 row-start-1 h-touch-target',
        )}
      >
        <Slider.Track className="h-1 w-full rounded-full bg-border">
          <Slider.Indicator className="rounded-full bg-primary" />
          <Slider.Thumb
            getAriaLabel={() => t($ => $.core.player.seek)}
            getAriaValueText={() => elapsed}
            className="size-3.5 rounded-full bg-foreground shadow-overlay has-focus-visible:ring-2 has-focus-visible:ring-ring"
          />
        </Slider.Track>
      </Slider.Control>
      {/* i18next-instrument-ignore: a sign, the same in every language */}
      <span className="justify-self-end">{`-${formatPosition(durationSeconds - shownSeconds)}`}</span>
    </Slider.Root>
  );
}

/**
 * The picture of what the Screen plays, or the scene at the position the User drags to, once the server
 * made its Thumbnail.
 */
export function RemotePicture({
  remote,
  draggedTo,
  width,
  className,
}: {
  remote: Remote;
  draggedTo: number | null;
  /** The widest it shows, in pixels */
  width: number;
  className?: string;
}) {
  const scene = draggedTo === null ? undefined : thumbnailAt(remote.thumbnails, draggedTo);
  return <VideoPicture image={remote.image} scene={scene} width={width} className={className} />;
}

/** The wide picture of what plays, or a scene of it, on a grey background until it loads, or without one. */
export function VideoPicture({
  image,
  scene,
  width,
  className,
}: {
  image: Image | null;
  scene?: Thumbnail;
  /** The widest it shows, in pixels */
  width: number;
  className?: string;
}) {
  return (
    <span className={cn('block aspect-video shrink-0 overflow-hidden bg-accent', className)}>
      {scene ? (
        <ThumbnailPicture thumbnail={scene} />
      ) : (
        image && <SizedImage image={image} width={width} className="size-full object-cover" />
      )}
    </span>
  );
}
