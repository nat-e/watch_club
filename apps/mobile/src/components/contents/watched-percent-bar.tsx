import type {WatchedPercent} from '@watchclub/core/watch-progress/watch-progress';
import {View} from 'react-native';

/** How far the User got, in a bar at the bottom of a Content's poster or an Episode's still. */
export function WatchedPercentBar({watched}: {watched: WatchedPercent}) {
  return (
    <View
      accessible
      accessibilityRole="progressbar"
      accessibilityLabel={watched.label}
      accessibilityValue={{min: 0, max: 100, now: watched.percent}}
      className="absolute inset-x-0 bottom-0 h-1 bg-border"
    >
      <View className="h-full bg-primary" style={{width: `${watched.percent}%`}} />
    </View>
  );
}
