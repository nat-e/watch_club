import type {VideoFileDetails} from '@watchclub/core/library/video-details';
import {Text, View} from 'react-native';

/** What tells a video from the others in a row of a sheet: a Version's, or a file's to download. */
export function VideoFileSummary({
  details,
  partNames = '',
}: {
  details: VideoFileDetails;
  /** The Parts it holds, such as "Prelims", or empty when they don't tell it from the others */
  partNames?: string;
}) {
  const {name, size, audioLanguages, fileName} = details;
  return (
    <View className="flex-1">
      <View className="flex-row items-baseline justify-between gap-2">
        <Text className="text-base font-semibold text-foreground">{name}</Text>
        <Text className="text-sm text-muted-foreground">{size}</Text>
      </View>
      {partNames !== '' && (
        <Text className="text-sm font-semibold text-foreground">{partNames}</Text>
      )}
      {audioLanguages !== '' && <Text className="text-sm text-foreground">{audioLanguages}</Text>}
      <Text className="text-xs text-muted-foreground">{fileName}</Text>
    </View>
  );
}
