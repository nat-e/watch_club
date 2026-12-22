-- The Contents that a User hid from their Continue Watching, until they play them again
CREATE TABLE hidden_from_continue_watching (
    user_id uuid NOT NULL REFERENCES users ON DELETE CASCADE,
    content_id uuid NOT NULL REFERENCES contents ON DELETE CASCADE,
    PRIMARY KEY (user_id, content_id)
);

-- Lets deleting a Content find its rows
CREATE INDEX hidden_from_continue_watching_content_id ON hidden_from_continue_watching (content_id);
