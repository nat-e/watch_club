-- When the last search couldn't read the video's chapters or its audio, null when it read everything.
-- The search stops counting a day later, so that the video is searched again. Nothing says which of
-- the existing searches failed: they stay null, and wait until their file changes
ALTER TABLE marker_searches ADD COLUMN unreadable_at timestamptz;
