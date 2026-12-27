/** The Credits of a video. In a file of its own, as the TV's code bundles it, without React. */
import type {Marker} from '@watchclub/api';

/** Returns the second the Credits start at, or undefined when WatchClub didn't find them. */
export function creditsStartOf(markers: Marker[]): number | undefined {
  return markers.find(({kind}) => kind === 'credits')?.start_seconds;
}
