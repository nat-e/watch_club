import type {Thumbnail} from '@watchclub/core/playback/thumbnails';
import {Image} from 'expo-image';
import {View} from 'react-native';

/** A Thumbnail, cut out of its sheet: whole, as large as a box of this width and height lets it be. */
export function ThumbnailImage({
  thumbnail,
  maxWidth,
  maxHeight,
}: {
  thumbnail: Thumbnail;
  maxWidth: number;
  maxHeight: number;
}) {
  const {url, width, height, coords, sheetWidth, sheetHeight} = thumbnail;
  const scale = Math.min(maxWidth / width, maxHeight / height);

  return (
    <View
      style={{width: width * scale, height: height * scale}}
      className="overflow-hidden bg-black"
    >
      <Image
        source={{uri: url}}
        // Another token each time the video plays makes another URL, which the disk needn't keep
        cachePolicy="memory"
        contentFit="fill"
        style={{
          position: 'absolute',
          width: sheetWidth * scale,
          height: sheetHeight * scale,
          left: -coords.x * scale,
          top: -coords.y * scale,
        }}
      />
    </View>
  );
}
