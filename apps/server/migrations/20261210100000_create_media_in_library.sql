-- Where a Media sits in watching order: a TV Show's seasons in order, then its specials, which are
-- season 0. Postgres compares the fields in turn, so sorting by it sorts the Media
CREATE TYPE watching_order AS (
    is_special boolean,
    group_number integer,
    number_in_group integer
);

-- The Media of a Content, each with the key that sorts it in watching order. A Movie, a Sports
-- Event and a Book have one Media, which comes first. Everything that plays or lists Media sorts
-- by this key, so they share one definition
--
-- It sorts the Media rather than number them: numbering takes a window function, which keeps
-- Postgres from reading a caller's filter through the view, so every lookup by Media or by Content
-- would scan every Media
CREATE VIEW media_in_watching_order AS
SELECT m.id AS media_id, m.content_id,
    ROW(m.group_number IS NOT DISTINCT FROM 0, m.group_number, m.number_in_group)::watching_order
        AS watching_order
FROM media m;

-- The Media that a Media File holds a Part of, in watching order: what being in the Library means
-- for a Media. The Player, a Content's page, the Library and the Content Requests read it, so they
-- share one definition. Play opens the first one of a Content
CREATE VIEW media_in_library AS
SELECT o.media_id, o.content_id, o.watching_order
FROM media_in_watching_order o
WHERE EXISTS (
    SELECT
    FROM media_parts p
    JOIN media_file_parts f ON f.media_part_id = p.id
    WHERE p.media_id = o.media_id
);
