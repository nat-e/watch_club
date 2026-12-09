-- A Book's one Media, which ebook files, such as EPUBs or PDFs, bring
ALTER TYPE media_type ADD VALUE 'ebook';

-- An ebook isn't read, so its Media File has no duration or bit rate, which only a video has. Its
-- format is its extension, such as `epub`, where a video's is ffprobe's name of its container
ALTER TABLE media_files
    ALTER COLUMN duration DROP NOT NULL,
    ALTER COLUMN bit_rate DROP NOT NULL,
    ADD CONSTRAINT media_files_duration_and_bit_rate_together
        CHECK ((duration IS NULL) = (bit_rate IS NULL));
