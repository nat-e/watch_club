-- What the Instance Administrator corrected of the tracks by hand, which wins over what their files
-- say. Null leaves a detail as the file says, so a correction only holds what differs from it
ALTER TABLE audio_tracks
    -- A canonical BCP 47 tag, as `language`
    ADD COLUMN corrected_language text;

ALTER TABLE text_tracks
    ADD COLUMN corrected_language text,
    ADD COLUMN corrected_is_forced boolean,
    ADD COLUMN corrected_is_sdh boolean;
