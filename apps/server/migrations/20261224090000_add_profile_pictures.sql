-- Names the file of the User's Profile Picture in the data folder. Null without one
ALTER TABLE users ADD COLUMN profile_picture_id uuid;
