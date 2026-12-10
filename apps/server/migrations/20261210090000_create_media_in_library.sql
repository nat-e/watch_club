-- The Media that a Media File holds a Part of: what being in the Library means for a Media. The
-- Player, a Content's page, the Library and the Content Requests read it, so they share one
-- definition
CREATE VIEW media_in_library AS
SELECT m.id AS media_id, m.content_id
FROM media m
WHERE EXISTS (
    SELECT
    FROM media_parts p
    JOIN media_file_parts f ON f.media_part_id = p.id
    WHERE p.media_id = m.id
);
