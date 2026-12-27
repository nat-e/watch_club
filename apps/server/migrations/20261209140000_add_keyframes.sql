-- The videos saved so far were read without their Keyframes. Nothing is deployed yet, so they go,
-- and the next import brings them back, with theirs. Ebooks have none, and stay
DELETE FROM media_files WHERE duration IS NOT NULL;

-- Where a video can be cut: the Keyframes of its Default Video Track, in order, which an import
-- reads from the index its file keeps of them
ALTER TABLE media_files
    -- When each Keyframe shows, in seconds
    ADD COLUMN keyframe_times double precision[],
    -- The bytes of video each Keyframe starts, up to the next one, which say how fast a stretch of
    -- the video plays
    ADD COLUMN keyframe_bytes bigint[],
    -- Every video has at least one Keyframe, as it has a duration, and an ebook neither. Each
    -- Keyframe's time comes with its bytes, so both arrays are as long as each other, and neither
    -- a time nor a count of bytes is ever negative
    ADD CONSTRAINT media_files_keyframes_with_duration CHECK (
        (keyframe_times IS NULL) = (duration IS NULL)
        AND (keyframe_bytes IS NULL) = (duration IS NULL)
        AND cardinality(keyframe_times) = cardinality(keyframe_bytes)
        AND cardinality(keyframe_times) > 0
        AND 0 <= ALL (keyframe_times)
        AND 0 <= ALL (keyframe_bytes)
    );
