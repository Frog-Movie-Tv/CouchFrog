-- Every profile is shown to the others on the instance; there is no longer a
-- switch to hide one, so accounts that had turned theirs off come back.
-- The column stays, which keeps the previous image able to run on this schema.
UPDATE app_user SET profile_public = 1;
