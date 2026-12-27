-- Polish as a Track Language
ALTER TABLE users
    DROP CONSTRAINT users_audio_language_check,
    DROP CONSTRAINT users_subtitle_language_check,
    DROP CONSTRAINT users_languages_without_subtitles_check,
    ADD CONSTRAINT users_audio_language_check
        CHECK (audio_language IN ('original', 'en', 'fr', 'pl')),
    ADD CONSTRAINT users_subtitle_language_check CHECK (subtitle_language IN ('en', 'fr', 'pl')),
    ADD CONSTRAINT users_languages_without_subtitles_check
        CHECK (languages_without_subtitles <@ ARRAY['en', 'fr', 'pl']);

-- Reads only find the Contents and Media with a row in the User's Locale, so each one gets a Polish
-- row at once: its English texts, as when saving finds no translation
INSERT INTO content_localizations (content_id, locale, title, overview, poster, trailer_url)
SELECT content_id, 'pl-PL', title, overview, poster, trailer_url
FROM content_localizations
WHERE locale = 'en-US';

INSERT INTO media_localizations (media_id, locale, title, overview)
SELECT media_id, 'pl-PL', title, overview
FROM media_localizations
WHERE locale = 'en-US';

-- Then a job per Content replaces them with TMDB's Polish texts, with the settings of
-- `RefreshContent`. Two start each second, the Library's newest first, so as not to flood TMDB, and
-- after the other jobs that wait. The other Metadata Providers have no translations
INSERT INTO jobs (queue, kind, args, priority, max_attempts, is_unique, run_at)
SELECT 'default', 'refresh_content', jsonb_build_object('content_id', id), 9, 3, true,
    now() + (row_number() OVER (ORDER BY added_to_library_at DESC NULLS LAST, id) - 1)
        * interval '500 milliseconds'
FROM contents
WHERE metadata_provider = 'tmdb'
ON CONFLICT (kind, args) WHERE is_unique AND state IN ('available', 'executing') DO NOTHING;
