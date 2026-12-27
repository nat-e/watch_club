-- A Chaptarr Source's metadata profile: which of an author's Books Chaptarr keeps when it adds the
-- author for a request. Only Chaptarr has one
ALTER TABLE sources
    ADD COLUMN metadata_profile_id integer,
    -- Shown with the Source, so that showing it doesn't call the app
    ADD COLUMN metadata_profile_name text,
    DROP CONSTRAINT sources_configuration_matches_source_type,
    DROP CONSTRAINT sources_media_type_matches_source_type,
    -- Each Source Type has its own Source Configuration, and only that
    ADD CONSTRAINT sources_configuration_matches_source_type CHECK (
        CASE source_type
            WHEN 'filesystem' THEN
                path IS NOT NULL
                AND num_nonnulls(
                    url, api_key_encrypted, quality_profile_id, quality_profile_name,
                    root_folder_path, local_root_folder_path, metadata_profile_id,
                    metadata_profile_name
                ) = 0
            ELSE
                path IS NULL
                AND num_nulls(
                    url, api_key_encrypted, quality_profile_id, quality_profile_name,
                    root_folder_path
                ) = 0
                -- Chaptarr's and only Chaptarr's
                AND num_nonnulls(metadata_profile_id, metadata_profile_name)
                    = CASE WHEN source_type = 'chaptarr' THEN 2 ELSE 0 END
        END
    ),
    -- Each app brings one Media Type
    ADD CONSTRAINT sources_media_type_matches_source_type CHECK (
        CASE source_type
            WHEN 'radarr' THEN media_type = 'movie'
            WHEN 'sonarr' THEN media_type = 'tv_show_episode'
            WHEN 'sportarr' THEN media_type = 'sports_event'
            WHEN 'chaptarr' THEN media_type = 'ebook'
            ELSE true
        END
    );
