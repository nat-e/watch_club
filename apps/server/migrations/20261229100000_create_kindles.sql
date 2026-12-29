-- The Kindles that the Users connected, which WatchClub emails their Books to
CREATE TABLE kindles (
    -- UUIDv7, so the IDs sort by when they were connected
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    user_id uuid NOT NULL REFERENCES users ON DELETE CASCADE,
    -- What tells it from the User's others
    name text NOT NULL,
    -- Its email address, in lowercase, which Amazon gave it
    address text NOT NULL,
    inserted_at timestamptz NOT NULL DEFAULT now(),

    -- Also finds the Kindles of a User
    CONSTRAINT kindles_user_id_address_key UNIQUE (user_id, address)
);
