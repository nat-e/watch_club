-- A Part's name from its Source, such as Sportarr's Main Card for the third Part of a UFC event.
-- Most Parts have none
ALTER TABLE media_parts ADD COLUMN name text CHECK (name <> '');
