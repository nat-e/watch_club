-- Where the User stopped, which Play resumes from. The four are null once they finished the Media,
-- until they play it again
ALTER TABLE watch_progress
    -- Counted through all the Media Files that the Media plays from
    ADD COLUMN position interval,
    -- How long those Media Files play
    ADD COLUMN duration interval CHECK (duration > interval '0'),
    -- The first Part of the Media File they stopped in. It says where to resume once that file is
    -- gone, such as when a better copy replaced it
    ADD COLUMN resume_part_number integer CHECK (resume_part_number > 0),
    -- Counted in that Media File
    ADD COLUMN resume_position interval,
    -- The last Media File played, which the Player keeps playing of several copies. Null when the
    -- User only marked the Media as watched, or once the file is gone
    ADD COLUMN last_media_file_id uuid REFERENCES media_files ON DELETE SET NULL,

    -- A Media can now start without being watched
    DROP CONSTRAINT watch_progress_watched,
    ADD CONSTRAINT watch_progress_watched_or_started
        CHECK (is_watched OR position IS NOT NULL),
    ADD CONSTRAINT watch_progress_whole_position
        CHECK (num_nulls(position, duration, resume_part_number, resume_position) IN (0, 4)),
    ADD CONSTRAINT watch_progress_position_in_media
        CHECK (
            interval '0' <= resume_position
            AND resume_position <= position
            AND position <= duration
        );

-- Lets deleting a Media File find its rows
CREATE INDEX watch_progress_last_media_file_id ON watch_progress (last_media_file_id)
    WHERE last_media_file_id IS NOT NULL;
