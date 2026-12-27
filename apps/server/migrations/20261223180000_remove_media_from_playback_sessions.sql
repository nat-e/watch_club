-- The Media File says which Media a TV plays. Dropping the column drops its index and the check that
-- names it, which comes back without it
ALTER TABLE playback_sessions
    DROP COLUMN media_id,
    ADD CONSTRAINT playback_sessions_tv_check CHECK (
        num_nulls(tv_name, media_file_id, position, is_paused, position_updated_at) = 0
        OR num_nonnulls(
            tv_name, media_file_id, audio_track_id, text_track_id, quality, position, is_paused,
            position_updated_at
        ) = 0
    );
