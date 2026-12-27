-- Lets a search of the Library find titles whatever their accents. The official Postgres image comes
-- with the extension, and the database's owner can create it without being a superuser
CREATE EXTENSION IF NOT EXISTS unaccent;
