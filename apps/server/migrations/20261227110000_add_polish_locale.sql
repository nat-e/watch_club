-- Apart from the migration that uses it, as Postgres can't use an enum's new value in the
-- transaction that adds it
ALTER TYPE locale ADD VALUE 'pl-PL';
