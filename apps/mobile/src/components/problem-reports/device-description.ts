import {Platform} from 'react-native';

/** Returns the phone's system and its version, with Android's model, such as "Android 16, Pixel 9". */
export function deviceDescription(): string {
  if (Platform.OS === 'android') {
    const {Release: version, Model: model} = Platform.constants;
    // i18next-instrument-ignore: names, the same in every language
    return `Android ${version}, ${model}`;
  }
  // i18next-instrument-ignore: names, the same in every language
  return Platform.OS === 'ios'
    ? `${Platform.constants.systemName} ${Platform.Version}`
    : `${Platform.OS} ${Platform.Version}`;
}
