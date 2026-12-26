-- What's wrong with a video, as the User picks it
CREATE TYPE problem_category AS ENUM (
    'audio', 'subtitles', 'picture_quality', 'slow', 'wrong_video', 'player', 'other'
);

-- What a User reported about the Media File they were playing, for the Instance Administrator
CREATE TABLE problem_reports (
    -- UUIDv7, so the IDs sort by when they were reported
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    reporter_id uuid NOT NULL REFERENCES users ON DELETE CASCADE,
    media_file_id uuid NOT NULL REFERENCES media_files ON DELETE CASCADE,
    category problem_category NOT NULL,
    -- Null without one
    comment text,

    -- What the Screen showed, null when it wasn't known. The tracks and the Quality have the names
    -- it showed, as reading the file again replaces its tracks
    "position" interval,
    audio text,
    subtitles text,
    quality text,
    -- The browser, the phone or the TV
    device text NOT NULL,

    -- When the Instance Administrator set it aside. Null while it's open
    archived_at timestamptz,
    inserted_at timestamptz NOT NULL DEFAULT now(),

    CONSTRAINT problem_reports_position_not_negative
        CHECK ("position" IS NULL OR "position" >= interval '0')
);

-- Lets the open and the archived reports list from the newest
CREATE INDEX problem_reports_archived ON problem_reports ((archived_at IS NOT NULL), id);

-- Let deleting a User or a Media File find their reports
CREATE INDEX problem_reports_reporter_id ON problem_reports (reporter_id);
CREATE INDEX problem_reports_media_file_id ON problem_reports (media_file_id);
