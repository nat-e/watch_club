import {useSafeAreaInsets} from 'react-native-safe-area-context';

/**
 * Returns the space that keeps what the Player shows over its video out of the notch, the round corners
 * and the home bar.
 */
export function useControlsPadding(): {
  paddingTop: number;
  paddingBottom: number;
  paddingLeft: number;
  paddingRight: number;
} {
  const {top, bottom, left, right} = useSafeAreaInsets();
  return {
    paddingTop: Math.max(top, 12),
    paddingBottom: Math.max(bottom, 12),
    paddingLeft: Math.max(left, 12),
    paddingRight: Math.max(right, 12),
  };
}
