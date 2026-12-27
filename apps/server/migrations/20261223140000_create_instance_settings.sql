-- What the Instance Administrator chooses for the whole Instance, in a single row that always exists
CREATE TABLE instance_settings (
    -- Always true, so that the table can't hold a second row
    is_singleton boolean PRIMARY KEY DEFAULT true CHECK (is_singleton),
    -- The Instance Name
    name text NOT NULL
);

INSERT INTO instance_settings (name) VALUES ('WatchClub');
