-- When the Content joined the Library: when a Media File first held a Part of one of its Media.
-- Null before. It stays when its Media Files change or go, so that an upgraded file or a new TV Show
-- Episode doesn't bring it back to the top of Browse's Recently added
ALTER TABLE contents ADD COLUMN added_to_library_at timestamptz;

-- The Contents already in the Library joined it when they were saved, the closest date there is
UPDATE contents c
SET added_to_library_at = c.inserted_at
WHERE EXISTS (
    SELECT FROM media m
    JOIN media_parts p ON p.media_id = m.id
    JOIN media_file_parts f ON f.media_part_id = p.id
    WHERE m.content_id = c.id
);
