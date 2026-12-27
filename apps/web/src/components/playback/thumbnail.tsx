import type {Thumbnail} from '@watchclub/core/playback/thumbnails';

/** The shape of the pictures that `ThumbnailPicture` fills, as `aspect-video` is */
const PICTURE_ASPECT = 16 / 9;

/** A Thumbnail in the middle of a 16:9 picture, whole, cut out of its sheet. */
export function ThumbnailPicture({thumbnail}: {thumbnail: Thumbnail}) {
  const {url, width, height, coords, sheetWidth, sheetHeight} = thumbnail;
  const aspect = width / height;
  const percent = (part: number, whole: number) => `${(part / whole) * 100}%`;

  return (
    <span className="grid size-full place-items-center bg-black">
      <span
        className="relative block overflow-hidden"
        style={{
          aspectRatio: aspect,
          width: percent(Math.min(aspect, PICTURE_ASPECT), PICTURE_ASPECT),
        }}
      >
        <img
          src={url}
          alt=""
          className="absolute max-w-none"
          style={{
            width: percent(sheetWidth, width),
            height: percent(sheetHeight, height),
            left: percent(-coords.x, width),
            top: percent(-coords.y, height),
          }}
        />
      </span>
    </span>
  );
}
