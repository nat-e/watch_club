-- What each User is watching now. One row per User, so that it plays on one Screen at a time: the
-- last one they pressed Play on
CREATE TABLE playback_sessions (
    user_id uuid PRIMARY KEY REFERENCES users ON DELETE CASCADE,
    -- The Player it plays in, by the ID the Player gave itself when it opened
    screen_id uuid NOT NULL
);
