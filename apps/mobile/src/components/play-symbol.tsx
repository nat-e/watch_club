import {Icon} from '@expo/ui';
import {SymbolView} from 'expo-symbols';
import {Platform} from 'react-native';
import {Path, Svg} from 'react-native-svg';

/** Play, for the platform's own controls. */
export const PLAY_ICON = Icon.select({
  ios: 'play.fill',
  android: import('../../assets/symbols/play.xml'),
});

/**
 * Play, as a solid triangle in the middle of a square of `size` points. Android's own symbols only
 * have its outline, which is hard to see on a button.
 * `assets/symbols/play.xml` is the same triangle.
 */
export function PlaySymbol({color, size}: {color: string; size: number}) {
  if (Platform.OS === 'ios') {
    return <SymbolView name="play.fill" tintColor={color} size={size} />;
  }
  return (
    <Svg width={size} height={size} viewBox="0 0 640 640">
      <Path d="M173,600L173,40L613,320L173,600Z" fill={color} />
    </Svg>
  );
}
