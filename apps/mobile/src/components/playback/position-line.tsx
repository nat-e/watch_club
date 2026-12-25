import {View} from 'react-native';

/** A thin line of how far a video is. */
export function PositionLine({
  positionSeconds,
  durationSeconds,
  className = '',
}: {
  positionSeconds: number;
  durationSeconds: number;
  className?: string;
}) {
  return (
    <View className={`h-1 bg-border ${className}`}>
      <View
        className="h-full bg-primary"
        style={{width: `${(positionSeconds / durationSeconds) * 100}%`}}
      />
    </View>
  );
}
