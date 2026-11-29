-- A Part of a Media, in watching order: what one Media File holds. Most Media have one Part, the
-- whole of it, such as a Movie's
CREATE TABLE media_parts (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    media_id uuid NOT NULL REFERENCES media ON DELETE CASCADE,
    -- From 1, in watching order
    number integer NOT NULL CHECK (number > 0),

    -- Also lists a Media's Parts, in order
    UNIQUE (media_id, number)
);

-- A file that a Source brings, such as a video, with what the disk said of it at its last import
CREATE TABLE media_files (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    source_id uuid NOT NULL REFERENCES sources ON DELETE CASCADE,
    -- Relative to the Source's folder: a Filesystem Source's path, or a Radarr, Sonarr or Sportarr
    -- Source's local root folder, else its app's root folder. Moving the folder then keeps the
    -- Media Files
    path text NOT NULL,
    size bigint NOT NULL CHECK (size >= 0),
    -- Its mtime: when its content was last written, which apps can set to any date, such as
    -- Radarr's "Change File Date"
    modified_at timestamptz NOT NULL,
    -- Its ctime: when its content or details, such as its name, last changed. Only the system sets
    -- it, so it catches a file that an app gave an old mtime
    changed_at timestamptz NOT NULL,

    -- A Source lists each of its files once, and imports find a file again by its path
    UNIQUE (source_id, path)
);

-- The Parts a Media File holds, none when it's Unmatched. A row goes with its file or its Part, so
-- a file whose Media a refresh deletes becomes Unmatched
CREATE TABLE media_file_parts (
    media_file_id uuid NOT NULL REFERENCES media_files ON DELETE CASCADE,
    media_part_id uuid NOT NULL REFERENCES media_parts ON DELETE CASCADE,
    PRIMARY KEY (media_file_id, media_part_id)
);

-- Lets playing a Part find its files, and deleting a Part its rows
CREATE INDEX media_file_parts_media_part_id ON media_file_parts (media_part_id);

-- A subtitle file next to a Media File's video, whose name starts with the video's, such as
-- `The Matrix (1999).en.srt`. It keeps its ID while its path stays the same, even when the file
-- changes, so that a subtitle choice saved later doesn't move to another one
CREATE TABLE subtitle_files (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    media_file_id uuid NOT NULL REFERENCES media_files ON DELETE CASCADE,
    -- Relative to the Source's folder, as a Media File's path
    path text NOT NULL,
    size bigint NOT NULL CHECK (size >= 0),
    -- Its mtime and ctime, as a Media File's
    modified_at timestamptz NOT NULL,
    changed_at timestamptz NOT NULL,

    -- One subtitle file can go with two copies of a video, so its path is unique per Media File
    UNIQUE (media_file_id, path)
);

-- When the Source's last Media Import was queued and finished. An import waits or runs when it was
-- queued after the last one finished, or before any finished, and less than an hour ago: an import
-- job stops after 59 minutes, so an older one crashed
ALTER TABLE sources
    ADD COLUMN last_import_queued_at timestamptz,
    ADD COLUMN last_import_finished_at timestamptz;
