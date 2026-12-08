-- What a Source's app last showed of the download of a Content WatchClub asked it for
CREATE TYPE download_state AS ENUM ('downloading', 'downloaded', 'needs_attention');

-- A User's request for WatchClub to bring a Content to the Library, for everybody. A Content has at
-- most one
CREATE TABLE content_requests (
    content_id uuid PRIMARY KEY REFERENCES contents ON DELETE CASCADE,
    -- The User who made it, until they're deleted
    requested_by_id uuid REFERENCES users ON DELETE SET NULL,
    -- When its Content first had Media Files. It stays set when they're gone
    completed_at timestamptz,
    inserted_at timestamptz NOT NULL DEFAULT now()
);

-- Lets deleting a User find their Content Requests
CREATE INDEX content_requests_requested_by_id ON content_requests (requested_by_id);
-- Lets the refresh every 10 seconds find the incomplete Content Requests, apart from the completed
-- ones, which pile up
CREATE INDEX content_requests_incomplete ON content_requests (content_id)
WHERE completed_at IS NULL;

-- The Users who follow a Content Request in My Requests: its Request Subscribers
CREATE TABLE request_subscribers (
    content_id uuid NOT NULL REFERENCES content_requests ON DELETE CASCADE,
    user_id uuid NOT NULL REFERENCES users ON DELETE CASCADE,
    -- When the User last opened My Requests while following it. The Content Request is Unseen until
    -- they do, and again once it's completed after
    last_seen_at timestamptz,
    inserted_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (content_id, user_id)
);

-- Lets My Requests and its count of Unseen Content Requests find a User's, and deleting a User
-- their rows
CREATE INDEX request_subscribers_user_id ON request_subscribers (user_id);

-- WatchClub's record of asking a Source to download the Content of a Content Request, with what its
-- app last showed of the download
CREATE TABLE source_requests (
    content_id uuid NOT NULL REFERENCES content_requests ON DELETE CASCADE,
    source_id uuid NOT NULL REFERENCES sources ON DELETE CASCADE,
    -- The app's ID of the Content, such as Radarr's ID of a Movie
    item_id integer NOT NULL,
    -- Null until the app shows something of the download
    download_state download_state,
    -- How much is downloaded, while downloading
    downloaded_percent smallint CHECK (downloaded_percent BETWEEN 0 AND 100),
    inserted_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (content_id, source_id),

    CONSTRAINT source_requests_percent_while_downloading CHECK (
        (download_state IS NOT DISTINCT FROM 'downloading') = (downloaded_percent IS NOT NULL)
    )
);

-- Lets deleting a Source find its Source Requests
CREATE INDEX source_requests_source_id ON source_requests (source_id);
