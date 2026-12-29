-- The links that sign a User in to the mobile app without their password. A User has one at most: a
-- new link replaces the last
CREATE TABLE app_sign_in_links (
    user_id uuid PRIMARY KEY REFERENCES users ON DELETE CASCADE,
    -- The SHA-256 hash of the token in the link, which is never stored itself
    token_hash bytea NOT NULL UNIQUE,
    expires_at timestamptz NOT NULL
);
