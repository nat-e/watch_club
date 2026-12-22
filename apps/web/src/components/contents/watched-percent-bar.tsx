import type {WatchedPercent} from '@watchclub/core/watch-progress/watch-progress';

/** How far the User got, in a bar at the bottom of a Content's poster or an Episode's still. */
export function WatchedPercentBar({watched}: {watched: WatchedPercent}) {
  return (
    <span
      role="progressbar"
      aria-label={watched.label}
      aria-valuenow={watched.percent}
      title={watched.label}
      className="absolute inset-x-0 bottom-0 h-1 bg-border"
    >
      <span className="block h-full bg-primary" style={{width: `${watched.percent}%`}} />
    </span>
  );
}
