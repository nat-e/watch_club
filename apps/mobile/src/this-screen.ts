/** The Screen that this app is, for the User's other devices. */
import type {Screen} from '@watchclub/api';
import {createScreenId} from '@watchclub/core/playback-sessions/playback-session';
import {Platform} from 'react-native';

/** Its ID stays the same for as long as the app runs, from one Player to the next. */
export const THIS_SCREEN: Screen = {
  id: createScreenId(),
  kind: Platform.isTV ? 'tv' : 'phone',
  name: deviceName(),
};

/** Returns the device's name, such as "iPhone", or the model on Android, such as "Pixel 9". */
function deviceName(): string {
  if (Platform.OS === 'android') {
    return Platform.constants.Model;
  }
  if (Platform.isTV) {
    // i18next-instrument-ignore: a name, the same in every language
    return 'Apple TV';
  }
  // i18next-instrument-ignore: names, the same in every language
  return Platform.OS === 'ios' && Platform.isPad ? 'iPad' : 'iPhone';
}
