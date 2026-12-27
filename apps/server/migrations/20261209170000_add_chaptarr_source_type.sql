-- Chaptarr, an app like Radarr for Books. Apart from the migration that uses it, as Postgres can't
-- use an enum's new value in the transaction that adds it
ALTER TYPE source_type ADD VALUE 'chaptarr';
