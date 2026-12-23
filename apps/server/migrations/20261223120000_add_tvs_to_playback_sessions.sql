-- A Playback Session can play on a TV, which the server tells what to play. A Player knows what it
-- plays by itself, so all of this is null while it's the Screen
ALTER TABLE playback_sessions
    -- As Google Cast names it, such as Living Room
    ADD COLUMN tv_name text,
    ADD COLUMN media_id uuid REFERENCES media ON DELETE CASCADE,
    ADD COLUMN media_file_id uuid REFERENCES media_files ON DELETE CASCADE,
    ADD COLUMN audio_track_id uuid REFERENCES audio_tracks ON DELETE SET NULL,
    -- Null without subtitles
    ADD COLUMN text_track_id uuid REFERENCES text_tracks ON DELETE SET NULL,
    -- The Quality the User picked, such as original or 720p, which the next Media Files play too when
    -- they have it. Null for Auto
    ADD COLUMN quality text,
    -- In the Media File, at `position_updated_at`
    ADD COLUMN position interval CHECK (position >= interval '0'),
    ADD COLUMN is_paused boolean,
    -- When the User cast, when the Media File started, then each time the TV reports, paused or not. A
    -- TV that lost its connection can come back for a while after it
    ADD COLUMN position_updated_at timestamptz,
    ADD CONSTRAINT playback_sessions_tv_check CHECK (
        num_nulls(tv_name, media_id, media_file_id, position, is_paused, position_updated_at) = 0
        OR num_nonnulls(
            tv_name, media_id, media_file_id, audio_track_id, text_track_id, quality, position,
            is_paused, position_updated_at
        ) = 0
    );

-- What deleting a Media, a Media File or a track looks for
CREATE INDEX playback_sessions_media_id ON playback_sessions (media_id)
    WHERE media_id IS NOT NULL;
CREATE INDEX playback_sessions_media_file_id ON playback_sessions (media_file_id)
    WHERE media_file_id IS NOT NULL;
CREATE INDEX playback_sessions_audio_track_id ON playback_sessions (audio_track_id)
    WHERE audio_track_id IS NOT NULL;
CREATE INDEX playback_sessions_text_track_id ON playback_sessions (text_track_id)
    WHERE text_track_id IS NOT NULL;
