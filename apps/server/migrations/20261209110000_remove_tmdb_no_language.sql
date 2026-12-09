-- TMDB gives `xx` as the original language of a Content without one, such as a film without
-- dialogue, which saving it now reads as none
UPDATE contents SET original_language = NULL WHERE original_language = 'xx';
