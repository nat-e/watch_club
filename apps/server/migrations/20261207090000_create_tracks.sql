-- The Media Files saved so far were never read. Nothing is deployed yet, so they go, and the next
-- import brings them back, read
DELETE FROM media_files;

-- What reading its video says of a Media File. A video without a duration isn't saved, as no
-- Player could play it
ALTER TABLE media_files
    -- ffprobe's name of its container, such as `matroska,webm`
    ADD COLUMN format text NOT NULL,
    ADD COLUMN duration interval NOT NULL CHECK (duration > interval '0'),
    -- In bits per second
    ADD COLUMN bit_rate bigint NOT NULL CHECK (bit_rate > 0);

-- The HDR format of a Video Track, with what a Dolby Vision one shows on a screen without Dolby
-- Vision: HDR10, HLG, SDR, or nothing right. None for SDR
CREATE TYPE hdr_format AS ENUM (
    'hdr10',
    'hlg',
    'dolby_vision',
    'dolby_vision_hdr10',
    'dolby_vision_hlg',
    'dolby_vision_sdr'
);

-- A picture stream of a Media File's video, which cover art isn't. Reading the video again replaces
-- them, as a changed file can be another release
CREATE TABLE video_tracks (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    media_file_id uuid NOT NULL REFERENCES media_files ON DELETE CASCADE,
    -- Its place among the video's streams
    stream_index integer NOT NULL CHECK (stream_index >= 0),
    -- Such as `hevc`
    codec text NOT NULL,
    -- Such as `Main 10`
    profile text,
    level integer CHECK (level >= 0),
    width integer NOT NULL CHECK (width > 0),
    height integer NOT NULL CHECK (height > 0),
    frame_rate double precision CHECK (frame_rate > 0),
    -- In bits per second
    bit_rate bigint CHECK (bit_rate > 0),
    bit_depth integer CHECK (bit_depth > 0),
    hdr_format hdr_format,
    is_default boolean NOT NULL,

    -- Also finds a Media File's tracks, which go with it
    UNIQUE (media_file_id, stream_index)
);

-- A sound stream of a Media File's video, such as the dialogue in one language, a commentary or an
-- audio description. Reading the video again replaces them
CREATE TABLE audio_tracks (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    media_file_id uuid NOT NULL REFERENCES media_files ON DELETE CASCADE,
    -- Its place among the video's streams
    stream_index integer NOT NULL CHECK (stream_index >= 0),
    -- Such as `eac3`
    codec text NOT NULL,
    -- A canonical BCP 47 tag, with its region or script, such as `fr-CA`
    language text,
    -- As the file names it
    title text,
    channels integer CHECK (channels > 0),
    is_default boolean NOT NULL,
    is_commentary boolean NOT NULL,
    is_audio_description boolean NOT NULL,

    -- Also finds a Media File's tracks, which go with it
    UNIQUE (media_file_id, stream_index)
);
