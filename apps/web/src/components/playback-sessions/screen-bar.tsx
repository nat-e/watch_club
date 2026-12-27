import {Link, useMatchRoute} from '@tanstack/react-router';
import type {ScreenKind} from '@watchclub/api';
import {type Remote, useRemote} from '@watchclub/core/playback-sessions/remote';
import {CastIcon, type LucideIcon, MonitorIcon, SmartphoneIcon} from 'lucide-react';
import {useState} from 'react';
import {useTranslation} from 'react-i18next';
import {toast} from 'sonner';
import {
  RemotePicture,
  SeekBar,
  TransportButtons,
} from '@/components/playback-sessions/screen-controls';

const SCREEN_ICONS: Record<ScreenKind, LucideIcon> = {
  browser: MonitorIcon,
  phone: SmartphoneIcon,
  tv: CastIcon,
};

/**
 * The bar docked at the bottom of every page while the Remote has a Screen to control, but the
 * Remote, which it opens.
 */
export function ScreenBar() {
  const matchRoute = useMatchRoute();
  const isOnRemote = matchRoute({to: '/remote'}) !== false;
  const remote = useRemote(message => {
    toast.error(message);
  });
  return isOnRemote || !remote ? null : <NowPlayingBar remote={remote} />;
}

/**
 * The Screen bar itself, while there's a Remote to show. It has a progress line and Play or Pause, then
 * all the main controls once it's wide.
 *
 * The page and the toasts stay above it with `--screen-bar-height`, which `index.css` sets.
 */
function NowPlayingBar({remote}: {remote: Remote}) {
  const {t} = useTranslation('core');
  const [draggedTo, setDraggedTo] = useState<number | null>(null);
  const {screen, isPaused, titles, positionSeconds, durationSeconds} = remote;
  const ScreenIcon = SCREEN_ICONS[screen.kind];
  return (
    <section
      data-screen-bar=""
      aria-label={t($ => $.core.remote.nowPlaying)}
      className="@container sticky bottom-0 z-20 mt-auto h-(--screen-bar-height) shrink-0 border-t border-border-subtle bg-popover"
    >
      <div className="relative flex h-full items-center gap-group px-related @3xl:grid @3xl:grid-cols-[1fr_min(40%,var(--container-md))_1fr] @3xl:px-page">
        {/* The whole bar opens the Remote, but its controls */}
        <Link
          to="/remote"
          className="flex min-w-0 flex-1 items-center gap-related rounded-control after:absolute after:inset-0"
        >
          <RemotePicture
            remote={remote}
            draggedTo={draggedTo}
            width={72}
            className="w-18 rounded-sm"
          />
          <span className="flex min-w-0 flex-col">
            <span className="truncate text-sm font-semibold">{titles.oneLine}</span>
            <span className="flex min-w-0 items-center gap-tight text-xs text-muted-foreground">
              <ScreenIcon className="size-icon-sm shrink-0" />
              <span className="truncate">
                {isPaused
                  ? t($ => $.core.remote.pausedOnScreen, {screen: screen.name})
                  : screen.name}
              </span>
            </span>
            <span className="sr-only">{t($ => $.core.remote.open)}</span>
          </span>
        </Link>
        <span aria-hidden="true" className="absolute inset-x-0 top-0 h-0.5 bg-border @3xl:hidden">
          <span
            className="block h-full bg-primary"
            style={{width: `${(positionSeconds / durationSeconds) * 100}%`}}
          />
        </span>
        <div className="z-1 flex flex-col">
          <div className="flex items-center justify-center gap-related">
            <TransportButtons remote={remote} size="default" skipClassName="@max-3xl:hidden" />
          </div>
          <SeekBar
            remote={remote}
            draggedTo={draggedTo}
            onDrag={setDraggedTo}
            layout="inline"
            className="@max-3xl:hidden"
          />
        </div>
      </div>
    </section>
  );
}
