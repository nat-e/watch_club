-- The Messages about one Content between the User who recommended it and the Users they recommended
-- it to
CREATE TABLE conversations (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    content_id uuid NOT NULL REFERENCES contents ON DELETE CASCADE,
    inserted_at timestamptz NOT NULL DEFAULT now()
);

-- Lets deleting a Content find its Conversations
CREATE INDEX conversations_content_id ON conversations (content_id);

-- What Participants post in a Conversation. Its first Message is the recommendation that started
-- it, whose author is the User who recommended the Content
CREATE TABLE messages (
    -- UUIDv7, so the IDs sort in posting order
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    conversation_id uuid NOT NULL REFERENCES conversations ON DELETE CASCADE,
    -- The User who posted it, until they're deleted
    author_id uuid REFERENCES users ON DELETE SET NULL,
    -- Null only for a recommendation without text
    text text,
    inserted_at timestamptz NOT NULL DEFAULT now(),

    -- Lists a Conversation's Messages in posting order, finds its first and last, and counts those
    -- after a read marker. The read markers reference it
    UNIQUE (conversation_id, id)
);

-- Lets deleting a User find their Messages
CREATE INDEX messages_author_id ON messages (author_id);

-- The Users in a Conversation, set when it starts, and how far each has read it
CREATE TABLE participants (
    conversation_id uuid NOT NULL REFERENCES conversations ON DELETE CASCADE,
    user_id uuid NOT NULL REFERENCES users ON DELETE CASCADE,
    -- The last Message the User has read: the Messages after it are unread. Null until they read any
    last_read_message_id uuid,
    inserted_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (conversation_id, user_id),

    -- Always a Message of the same Conversation. Only deleting the Conversation deletes Messages
    FOREIGN KEY (conversation_id, last_read_message_id) REFERENCES messages (conversation_id, id)
        ON DELETE SET NULL (last_read_message_id)
);

-- Lets the Inbox find a User's Conversations, and deleting a User their rows
CREATE INDEX participants_user_id ON participants (user_id);
