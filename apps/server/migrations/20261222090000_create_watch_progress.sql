-- What a User watched of a Media. No row means they haven't started it
CREATE TABLE watch_progress (
    user_id uuid NOT NULL REFERENCES users ON DELETE CASCADE,
    media_id uuid NOT NULL REFERENCES media ON DELETE CASCADE,
    is_watched boolean NOT NULL,
    -- The last time they marked it as watched
    last_watched_at timestamptz NOT NULL,
    PRIMARY KEY (user_id, media_id),

    -- Marking is the only way to start a Media, until the Player saves its position
    CONSTRAINT watch_progress_watched CHECK (is_watched)
);

-- Lets deleting a Media find its rows
CREATE INDEX watch_progress_media_id ON watch_progress (media_id);
