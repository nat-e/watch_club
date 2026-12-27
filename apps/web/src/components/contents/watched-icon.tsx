import {CircleCheckIcon, CircleIcon} from 'lucide-react';

/** The circle of a control that marks something as watched, with a check once it is. */
export function WatchedIcon({isWatched}: {isWatched: boolean}) {
  return isWatched ? <CircleCheckIcon className="text-success" /> : <CircleIcon />;
}
