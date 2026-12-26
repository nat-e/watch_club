-- A part of a video that the Player acts on: it offers to skip an Intro and a Recap
CREATE TYPE marker_kind AS ENUM ('intro', 'recap', 'credits');

-- Where a Marker comes from: a named chapter of its video, or the audio that its TV Show Episode
-- shares with others of its season
CREATE TYPE marker_source AS ENUM ('chapter', 'audio');

-- The last search for the Markers of a Media File. It's current while its size and modification time
-- are the Media File's: only then do its Markers count, and is the file not searched again. A change
-- of the rules empties this table, to search every video again
CREATE TABLE marker_searches (
    media_file_id uuid PRIMARY KEY REFERENCES media_files ON DELETE CASCADE,
    -- Of the file searched
    size bigint NOT NULL,
    modified_at timestamptz NOT NULL,
    -- Whether the data folder has the fingerprints of its audio: not for a Movie, nor for a video
    -- without audio, or whose audio can't be read
    has_fingerprints boolean NOT NULL,
    -- The season whose TV Show Episodes it was last compared with, null until then. It's only compared
    -- with the file's season now, so it can name a TV Show that's gone
    compared_content_id uuid,
    compared_season integer,

    CONSTRAINT marker_searches_whole_season
        CHECK ((compared_content_id IS NULL) = (compared_season IS NULL))
);

-- What a search found: at most one Marker of each kind
CREATE TABLE markers (
    media_file_id uuid NOT NULL REFERENCES marker_searches ON DELETE CASCADE,
    kind marker_kind NOT NULL,
    source marker_source NOT NULL,
    -- From the beginning of the video
    start_seconds double precision NOT NULL,
    end_seconds double precision NOT NULL,

    PRIMARY KEY (media_file_id, kind),
    CONSTRAINT markers_in_order CHECK (0 <= start_seconds AND start_seconds < end_seconds)
);

-- The jobs that read whole videos now have a queue of their own, which runs one at a time
UPDATE jobs SET queue = 'media' WHERE kind = 'make_thumbnails' AND state = 'available';
