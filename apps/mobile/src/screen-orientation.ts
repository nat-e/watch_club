/**
 * Which way the app's screens turn: a phone's stay in portrait, but the Player, while a tablet's and
 * a TV's turn freely. Each screen's `orientation` option says so, in the root layout.
 */
import {Dimensions, Platform, useWindowDimensions} from 'react-native';
import {featureFlags} from 'react-native-screens';

// Lets the screens inside the tabs take the orientation of the root's on iOS, as they do on Android
// TODO: remove it once react-native-screens turns it on by itself, after
// https://github.com/software-mansion/react-native-screens/pull/4408
featureFlags.experiment.iosOrientationInheritanceFixEnabled = true;

/** The shortest side of the smallest tablets, in points, as Android tells them from phones */
const MIN_TABLET_SIDE = 600;

/** Returns whether the app runs on a phone, which a foldable is until it's unfolded. */
export function useIsPhone(): boolean {
  // Draws again when the screen changes, such as when a phone unfolds. The window itself can be
  // smaller than the screen, on a tablet that shows two apps
  useWindowDimensions();
  const {width, height} = Dimensions.get('screen');
  return !Platform.isTV && Math.min(width, height) < MIN_TABLET_SIDE;
}
