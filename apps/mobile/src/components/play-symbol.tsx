import {Icon} from '@expo/ui';
import {type SFSymbol, SymbolView} from 'expo-symbols';
import {Platform} from 'react-native';
import {Path, Svg} from 'react-native-svg';

/** Play, for the platform's own controls. */
export const PLAY_ICON = Icon.select({
  ios: 'play.fill',
  android: import('../../assets/symbols/play.xml'),
});

/**
 * Play, as a solid triangle in the middle of a square of `size` points.
 * `assets/symbols/play.xml` is the same triangle.
 */
export function PlaySymbol({color, size}: {color: string; size: number}) {
  return (
    <SolidSymbol
      iosName="play.fill"
      androidPath="M173,600L173,40L613,320L173,600Z"
      color={color}
      size={size}
    />
  );
}

/** Play while the video `isPaused`, else Pause, in the same place and size. */
export function PlayOrPauseSymbol({
  isPaused,
  color,
  size,
}: {
  isPaused: boolean;
  color: string;
  size: number;
}) {
  if (isPaused) {
    return <PlaySymbol color={color} size={size} />;
  }
  return (
    <SolidSymbol
      iosName="pause.fill"
      androidPath="M80,600L80,40L240,40L240,600L80,600ZM400,600L400,40L560,40L560,600L400,600Z"
      color={color}
      size={size}
    />
  );
}

/**
 * A solid symbol. Android's own symbols only have their outline, which is hard to see on a button,
 * so `androidPath` draws it, in a square of 640.
 */
function SolidSymbol({
  iosName,
  androidPath,
  color,
  size,
}: {
  iosName: SFSymbol;
  androidPath: string;
  /** In a syntax that react-native-svg reads too: not `rgb(0 0 0 / 40%)` */
  color: string;
  size: number;
}) {
  if (Platform.OS === 'ios') {
    return <SymbolView name={iosName} tintColor={color} size={size} />;
  }
  return (
    <Svg width={size} height={size} viewBox="0 0 640 640">
      <Path d={androidPath} fill={color} />
    </Svg>
  );
}
