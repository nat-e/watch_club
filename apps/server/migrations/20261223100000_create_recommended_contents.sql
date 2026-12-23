-- The Contents that other Users recommended to each User, each once. A recommendation is its
-- Conversation's first Message
CREATE VIEW recommended_contents AS
SELECT DISTINCT p.user_id, cv.content_id
FROM participants p
JOIN conversations cv ON cv.id = p.conversation_id
CROSS JOIN LATERAL (
    SELECT m.author_id
    FROM messages m
    WHERE m.conversation_id = p.conversation_id
    ORDER BY m.id
    LIMIT 1
) recommendation
-- A deleted User's recommendation, whose author is null, still counts
WHERE recommendation.author_id IS DISTINCT FROM p.user_id;
