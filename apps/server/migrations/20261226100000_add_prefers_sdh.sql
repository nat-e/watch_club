-- Whether each User wants the SDH Text Track of each language that has one, which nobody chose yet
ALTER TABLE users ADD COLUMN prefers_sdh boolean NOT NULL DEFAULT false;

-- The server sets it for new Users
ALTER TABLE users ALTER COLUMN prefers_sdh DROP DEFAULT;
