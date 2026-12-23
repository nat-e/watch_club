-- Whether each Media is released, for what Users can watch: only a TV Show Episode waits for its
-- release date, in UTC, and any other Media counts as released. It isn't what Not Released means for
-- a Content Request, which waits for its Content's release date, a Movie's included
CREATE VIEW media_releases AS
SELECT m.id AS media_id, m.content_id,
    m.media_type <> 'tv_show_episode'
        OR coalesce(m.release_date <= (now() AT TIME ZONE 'UTC')::date, false) AS is_released
FROM media m;

-- The Contents that each User has Watched: all their released Media, one at least. The play state
-- and Browse's filter read it, so a poster's badge and the filter can't disagree
--
-- It pairs Users with Contents rather than count each User's Media: counting takes a GROUP BY,
-- which Postgres can't join to one Content at a time, and whose size it misjudges
CREATE VIEW watched_contents AS
SELECT u.id AS user_id, c.id AS content_id
FROM users u
CROSS JOIN contents c
WHERE EXISTS (
        SELECT FROM media_releases r WHERE r.content_id = c.id AND r.is_released
    )
    AND NOT EXISTS (
        SELECT
        FROM media_releases r
        WHERE r.content_id = c.id
            AND r.is_released
            AND NOT EXISTS (
                SELECT
                FROM watch_progress w
                WHERE w.user_id = u.id AND w.media_id = r.media_id AND w.is_watched
            )
    );
