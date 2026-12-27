-- What a User finished playing in one go, such as an evening of Episodes: one line of the Activity
-- Feed. A refresh that deletes all its Media leaves it without events, and the feed then skips it
CREATE TABLE feed_entries (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    user_id uuid NOT NULL REFERENCES users ON DELETE CASCADE,
    -- When its first event came, from which the entry takes others in for 12 hours
    started_at timestamptz NOT NULL DEFAULT now(),
    -- When its latest event came, which orders the feed
    latest_at timestamptz NOT NULL DEFAULT now()
);

-- Reads the feed's pages, the latest entry first
CREATE INDEX feed_entries_latest_at ON feed_entries (latest_at, id);
-- Finds the entry that a User's next event joins, and lets deleting a User find their rows
CREATE INDEX feed_entries_user_id ON feed_entries (user_id, started_at);

-- A Media that a User finished playing, once per entry
CREATE TABLE feed_events (
    feed_entry_id uuid NOT NULL REFERENCES feed_entries ON DELETE CASCADE,
    media_id uuid NOT NULL REFERENCES media ON DELETE CASCADE,
    -- When the User finished it
    inserted_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (feed_entry_id, media_id)
);

-- Lets deleting a Media find its rows
CREATE INDEX feed_events_media_id ON feed_events (media_id);
