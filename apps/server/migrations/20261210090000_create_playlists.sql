-- What a User a Playlist is shared with can do: View it, or Edit it to also add and remove Content
CREATE TYPE playlist_access AS ENUM ('view', 'edit');

-- A named collection of Content owned by one User, private until they share it with other Users
CREATE TABLE playlists (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    owner_id uuid NOT NULL REFERENCES users ON DELETE CASCADE,
    -- Null for To Watch, which the apps name in the User's language
    name text,
    -- Whether it's the To Watch its owner started with
    is_to_watch boolean NOT NULL DEFAULT false,
    inserted_at timestamptz NOT NULL DEFAULT now(),

    -- Renaming To Watch breaks it, which is how the domain tells it apart
    CONSTRAINT playlists_named_unless_to_watch CHECK ((name IS NULL) = is_to_watch)
);

-- Lists a User's Playlists, and lets deleting a User find them
CREATE INDEX playlists_owner_id ON playlists (owner_id);
-- A User has at most one To Watch
CREATE UNIQUE INDEX playlists_one_to_watch ON playlists (owner_id) WHERE is_to_watch;

-- A Content in a Playlist, with who added it and when
CREATE TABLE playlist_items (
    -- UUIDv7, so the IDs sort in the order Contents were added, and a page starts after one even
    -- once it's removed
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    playlist_id uuid NOT NULL REFERENCES playlists ON DELETE CASCADE,
    content_id uuid NOT NULL REFERENCES contents ON DELETE CASCADE,
    -- The User who added it, until they're deleted
    added_by_id uuid REFERENCES users ON DELETE SET NULL,
    inserted_at timestamptz NOT NULL DEFAULT now(),

    -- A Playlist holds a Content at most once. Also finds whether it holds one, and counts its
    -- Contents
    UNIQUE (playlist_id, content_id)
);

-- Reads a Playlist's pages, the last added first, and its last added poster
CREATE INDEX playlist_items_playlist_id_id ON playlist_items (playlist_id, id);
-- Finds the Playlists that hold a Content, and lets deleting a Content find its rows
CREATE INDEX playlist_items_content_id ON playlist_items (content_id);
-- Lets deleting a User find the Contents they added
CREATE INDEX playlist_items_added_by_id ON playlist_items (added_by_id);

-- The Users a Playlist is shared with, and what each can do with it. Its owner has none
CREATE TABLE playlist_accesses (
    playlist_id uuid NOT NULL REFERENCES playlists ON DELETE CASCADE,
    user_id uuid NOT NULL REFERENCES users ON DELETE CASCADE,
    access playlist_access NOT NULL,
    -- Whether the User hasn't left their Playlists since the Playlist was shared with them
    is_shared_unseen boolean NOT NULL DEFAULT true,
    -- When it was shared with the User, which orders the Playlists shared with them
    inserted_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (playlist_id, user_id)
);

-- Finds the Playlists shared with a User and counts the Shared Unseen ones, and lets deleting a
-- User find their rows
CREATE INDEX playlist_accesses_user_id ON playlist_accesses (user_id);

-- Every User started with To Watch
INSERT INTO playlists (owner_id, is_to_watch)
SELECT id, true FROM users;
