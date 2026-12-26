import {Radio} from '@base-ui/react/radio';
import {RadioGroup} from '@base-ui/react/radio-group';
import {Link} from '@tanstack/react-router';
import {
  type Remote,
  type RemoteChoices,
  type UpNextVideo,
  useRemote,
  useUpNext,
} from '@watchclub/core/playback-sessions/remote';
import {
  type ReportedPlayback,
  reportedPlaybackOnScreen,
} from '@watchclub/core/problem-reports/problem-reports';
import {cn} from 'cn';
import {CastIcon, ChevronDownIcon, CircleStopIcon, FlagIcon, MonitorPlayIcon} from 'lucide-react';
import {type ReactNode, useId, useState} from 'react';
import {useTranslation} from 'react-i18next';
import {toast} from 'sonner';
import {
  RemotePicture,
  SeekBar,
  TransportButtons,
  VideoPicture,
} from '@/components/playback-sessions/tv-controls';
import {ReportProblemDialog} from '@/components/problem-reports/report-problem-dialog';
import {Button, buttonVariants} from '@/components/ui/button';
import {
  Empty,
  EmptyContent,
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  EmptyTitle,
} from '@/components/ui/empty';
import {toggleVariants} from '@/components/ui/toggle';

/**
 * The Remote, which controls what the User's TV, or their Player in a browser, plays: the main
 * controls, then Up next and the settings, the audio, the subtitles and the Quality. They're side by
 * side where the page is wide, and behind a switch elsewhere. Empty without a Screen to control.
 */
export function RemoteControl({
  onClose,
  onStopped,
  onWatchHere,
}: {
  onClose: () => void;
  /** Leaves the Remote once the User stopped casting */
  onStopped: () => void;
  /** Plays the Media File in this browser, from this second */
  onWatchHere: (mediaFileId: string, positionSeconds: number) => void;
}) {
  const {t} = useTranslation('core');
  const remote = useRemote(showError);
  // What the Screen showed as the form opened. It's kept here, so the form stays, with what the User
  // wrote, once the Screen plays something else or stops
  const [reported, setReported] = useState<ReportedPlayback | null>(null);

  return (
    <>
      <header className="sticky top-0 z-10 bg-background">
        {/* The Screen's name stays centered, with the close button on its left */}
        <div className="mx-auto grid h-row-lg w-full max-w-5xl grid-cols-[1fr_auto_1fr] items-center gap-related px-tight md:px-page">
          <Button
            variant="ghost"
            size="icon"
            aria-label={t($ => $.core.remote.close)}
            title={t($ => $.core.remote.close)}
            onClick={onClose}
            className="justify-self-start text-foreground max-md:rounded-full! pointer-coarse:size-touch-target"
          >
            <ChevronDownIcon />
          </Button>
          <h1 className="flex min-w-0 flex-col items-center text-center">
            {remote && (
              <span className="text-xs font-normal text-muted-foreground">
                {remote.isPaused ? t($ => $.core.remote.pausedOn) : t($ => $.core.remote.playingOn)}
              </span>
            )}
            <span className="max-w-full truncate text-sm font-semibold">
              {remote?.screenName ?? t($ => $.core.remote.title)}
            </span>
          </h1>
        </div>
      </header>
      {!remote ? (
        <NothingPlaying />
      ) : (
        <div className="@container">
          <div className="mx-auto flex w-full max-w-5xl flex-col gap-cluster px-page pb-page-y @3xl:flex-row @3xl:items-start @3xl:gap-section">
            <NowPlaying
              remote={remote}
              onStopped={onStopped}
              onWatchHere={onWatchHere}
              onReportProblem={() => {
                setReported(reportedPlaybackOnScreen(remote));
              }}
            />
            <UpNextAndSettings remote={remote} />
          </div>
        </div>
      )}
      {reported && (
        <ReportProblemDialog
          playback={reported}
          onClose={() => {
            setReported(null);
          }}
        />
      )}
    </>
  );
}

function showError(message: string) {
  toast.error(message);
}

/** The Remote without a Screen to control, which says what it's for. */
function NothingPlaying() {
  const {t} = useTranslation('core');
  return (
    <div className="px-page py-section">
      <Empty>
        <EmptyHeader>
          <EmptyMedia variant="icon">
            <CastIcon />
          </EmptyMedia>
          <EmptyTitle>{t($ => $.core.remote.nothingPlaying)}</EmptyTitle>
          <EmptyDescription>{t($ => $.core.remote.nothingPlayingDescription)}</EmptyDescription>
        </EmptyHeader>
        <EmptyContent>
          <Link to="/browse" className={buttonVariants({variant: 'secondary'})}>
            {t($ => $.core.remote.browse)}
          </Link>
        </EmptyContent>
      </Empty>
    </div>
  );
}

/**
 * The picture and titles of what the Screen plays, its main controls, Stop casting on a TV or Watch
 * here for a Player, and Report a problem, which doesn't pause the Screen.
 */
function NowPlaying({
  remote,
  onStopped,
  onWatchHere,
  onReportProblem,
}: {
  remote: Remote;
  onStopped: () => void;
  onWatchHere: (mediaFileId: string, positionSeconds: number) => void;
  onReportProblem: () => void;
}) {
  const {t} = useTranslation('core');
  const {screenName, titles, stopCasting} = remote;
  const [draggedTo, setDraggedTo] = useState<number | null>(null);

  return (
    <section
      aria-label={t($ => $.core.remote.nowPlaying)}
      className="flex flex-col gap-group @3xl:sticky @3xl:top-row-lg @3xl:w-sm @3xl:shrink-0"
    >
      <div className="flex items-center gap-group @3xl:flex-col @3xl:items-stretch">
        <RemotePicture
          remote={remote}
          draggedTo={draggedTo}
          width={384}
          className="w-28 rounded-control @3xl:w-full @3xl:rounded-card @3xl:shadow-card"
        />
        <div className="flex min-w-0 flex-1 flex-col gap-tight">
          <h2 className="truncate font-semibold @3xl:font-heading @3xl:text-2xl">{titles.title}</h2>
          {titles.subtitle !== null && (
            <p className="truncate text-sm text-muted-foreground @3xl:text-base">
              {titles.subtitle}
            </p>
          )}
        </div>
      </div>
      <SeekBar remote={remote} draggedTo={draggedTo} onDrag={setDraggedTo} layout="stacked" />
      <div className="flex items-center justify-center gap-cluster">
        <TransportButtons remote={remote} size="large" />
      </div>
      <div className="flex flex-wrap justify-center gap-related">
        {remote.isOnTv ? (
          <Button
            variant="secondary"
            size="sm"
            aria-label={t($ => $.core.remote.stopCastingTo, {tv: screenName})}
            onClick={() => {
              void stopCasting().then(message => {
                if (message !== null) {
                  toast.success(message);
                  onStopped();
                }
              });
            }}
            className="pointer-coarse:min-h-touch-target"
          >
            <CircleStopIcon />
            {t($ => $.core.remote.stopCasting)}
          </Button>
        ) : (
          <Button
            variant="secondary"
            size="sm"
            onClick={() => {
              onWatchHere(remote.mediaFileId, remote.currentPosition());
            }}
            className="pointer-coarse:min-h-touch-target"
          >
            <MonitorPlayIcon />
            {t($ => $.core.remote.watchHere)}
          </Button>
        )}
        <Button
          variant="secondary"
          size="sm"
          onClick={onReportProblem}
          className="pointer-coarse:min-h-touch-target"
        >
          <FlagIcon />
          {t($ => $.core.reportProblem.title)}
        </Button>
      </div>
    </section>
  );
}

/** Up next, unless nothing follows, and the settings. A switch shows one of them on narrow pages. */
function UpNextAndSettings({remote}: {remote: Remote}) {
  const {t} = useTranslation('core');
  const upNext = useUpNext(showError);
  const [picked, setPicked] = useState<'upNext' | 'settings'>('upNext');
  const hasUpNext = upNext.length > 0;
  const shownWhenNarrow = hasUpNext ? picked : 'settings';

  return (
    <section
      aria-label={t($ => $.core.remote.more)}
      className="flex min-w-0 flex-1 flex-col gap-cluster"
    >
      {hasUpNext && (
        <RadioGroup
          aria-label={t($ => $.core.remote.sections)}
          value={picked}
          onValueChange={section => {
            setPicked(section);
          }}
          className="flex gap-related @3xl:hidden"
        >
          {/* `cn` lets the pill's classes replace the toggle's defaults */}
          <Radio.Root value="upNext" className={cn(toggleVariants({variant: 'pill', size: 'sm'}))}>
            {t($ => $.core.remote.upNext)}
          </Radio.Root>
          <Radio.Root
            value="settings"
            className={cn(toggleVariants({variant: 'pill', size: 'sm'}))}
          >
            {t($ => $.core.player.settings)}
          </Radio.Root>
        </RadioGroup>
      )}
      {hasUpNext && (
        <RemoteSection
          title={t($ => $.core.remote.upNext)}
          hasSwitch
          className={cn(shownWhenNarrow !== 'upNext' && '@max-3xl:hidden')}
        >
          <ul className="-mx-related flex flex-col gap-px">
            {upNext.map(video => (
              <UpNextRow key={video.id} video={video} />
            ))}
          </ul>
        </RemoteSection>
      )}
      <RemoteSection
        title={t($ => $.core.player.settings)}
        hasSwitch={hasUpNext}
        className={cn(shownWhenNarrow !== 'settings' && '@max-3xl:hidden')}
      >
        <div className="flex flex-col gap-cluster">
          {remote.audio && (
            <ChoiceChips label={t($ => $.core.player.audio)} choices={remote.audio} />
          )}
          <ChoiceChips label={t($ => $.core.player.subtitles)} choices={remote.subtitles} />
          {remote.quality && (
            <ChoiceChips label={t($ => $.core.player.quality)} choices={remote.quality} />
          )}
        </div>
      </RemoteSection>
    </section>
  );
}

function RemoteSection({
  title,
  hasSwitch,
  className,
  children,
}: {
  title: string;
  /** Whether the switch already shows its title on narrow pages */
  hasSwitch: boolean;
  className: string;
  children: ReactNode;
}) {
  const headingId = useId();
  return (
    <section aria-labelledby={headingId} className={cn('flex flex-col gap-group', className)}>
      <h2 id={headingId} className={cn('text-base font-semibold', hasSwitch && '@max-3xl:sr-only')}>
        {title}
      </h2>
      {children}
    </section>
  );
}

/** A video that plays next, which a press plays now. */
function UpNextRow({video}: {video: UpNextVideo}) {
  const {title, details, image, play} = video;
  return (
    <li>
      <button
        type="button"
        onClick={play}
        className="flex w-full items-center gap-group rounded-control p-related text-left transition-colors hover:bg-accent"
      >
        <VideoPicture image={image} width={112} className="w-28 rounded-control" />
        <span className="flex min-w-0 flex-1 flex-col gap-tight">
          <span className="truncate text-sm font-semibold">{title}</span>
          <span className="truncate text-xs text-muted-foreground">{details}</span>
        </span>
      </button>
    </li>
  );
}

/** The tracks or the Qualities, with the one that plays in pink, even when it's the only one. */
function ChoiceChips({label, choices}: {label: string; choices: RemoteChoices}) {
  const {options, selectedId, pick} = choices;
  const labelId = useId();
  return (
    <div className="flex flex-col gap-related">
      <h3 id={labelId} className="text-sm font-semibold text-muted-foreground">
        {label}
      </h3>
      <RadioGroup
        aria-labelledby={labelId}
        value={selectedId}
        onValueChange={id => {
          pick(id);
        }}
        className="flex flex-wrap gap-related"
      >
        {options.map(option => (
          <Radio.Root
            key={option.id}
            value={option.id}
            className={cn(toggleVariants({variant: 'chip', size: 'sm'}))}
          >
            {option.label}
          </Radio.Root>
        ))}
      </RadioGroup>
    </div>
  );
}
