-- How WatchClub's connection to the mail server is encrypted: from its start, once it's open, or
-- never
CREATE TYPE mail_security AS ENUM ('tls', 'starttls', 'none');

-- The host's mail server, which WatchClub sends emails through. It has no row until the Instance
-- Administrator sets it up
CREATE TABLE mail_server (
    -- Always true, so that the table can't hold a second row
    is_singleton boolean PRIMARY KEY DEFAULT true CHECK (is_singleton),
    -- The address the emails come from
    sender_address text NOT NULL,
    host text NOT NULL,
    port integer NOT NULL CHECK (port BETWEEN 1 AND 65535),
    security mail_security NOT NULL,
    -- Null when the mail server takes emails without signing in. The password is encrypted with the
    -- server's ENCRYPTION_KEY, as the server's `EncryptedSecret` stores it
    username text,
    password_encrypted bytea,

    CONSTRAINT mail_server_credentials_both_or_none
        CHECK (num_nulls(username, password_encrypted) IN (0, 2))
);
