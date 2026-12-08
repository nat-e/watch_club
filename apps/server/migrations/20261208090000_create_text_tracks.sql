-- The Media Files saved so far have no Text Tracks. Nothing is deployed yet, so they go, and the
-- next import brings them back, read
DELETE FROM media_files;

-- Lets a Text Track's foreign key check that its Subtitle File is its Media File's
ALTER TABLE subtitle_files ADD UNIQUE (id, media_file_id);

-- A stream of subtitles, as text or pictures, in a Media File's video or in one of its Subtitle
-- Files. Reading its file again replaces them, as a changed file can be another release
CREATE TABLE text_tracks (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    media_file_id uuid NOT NULL REFERENCES media_files ON DELETE CASCADE,
    -- The Subtitle File it's in, one of its Media File's, or none when it's in the video
    subtitle_file_id uuid,
    -- Its place among the streams of its file: the video, or its Subtitle File
    stream_index integer NOT NULL CHECK (stream_index >= 0),
    -- Such as `subrip`, or `hdmv_pgs_subtitle` for pictures
    codec text NOT NULL,
    -- A canonical BCP 47 tag, with its region or script, such as `pt-BR`
    language text,
    -- As the video names it, or what its Subtitle File's name adds to its video's, in lowercase,
    -- such as `fr.forced`
    title text,
    is_default boolean NOT NULL,
    is_forced boolean NOT NULL,
    is_sdh boolean NOT NULL,

    FOREIGN KEY (subtitle_file_id, media_file_id)
        REFERENCES subtitle_files (id, media_file_id) ON DELETE CASCADE,
    -- Also finds a Media File's tracks, which go with it, and those in its video
    UNIQUE NULLS NOT DISTINCT (media_file_id, subtitle_file_id, stream_index)
);

-- Lets reading a Subtitle File again replace its tracks, and deleting it delete them
CREATE INDEX text_tracks_subtitle_file_id ON text_tracks (subtitle_file_id);
