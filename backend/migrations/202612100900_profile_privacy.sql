-- Who may see a profile, and which parts of it stay with its owner.
--
-- profile_visibility: 'public' (anyone, signed in or not), 'members' (anyone
-- signed in), 'following' (accounts this one follows), 'private' (nobody
-- else). profile_public stays, written as visibility = 'public', so the
-- previous image hides every profile that is not fully public.
-- profile_hides: a comma-separated list of 'library', 'ratings', 'stats'.
ALTER TABLE app_user ADD COLUMN profile_visibility TEXT NOT NULL DEFAULT 'public';
ALTER TABLE app_user ADD COLUMN profile_hides TEXT NOT NULL DEFAULT '';
UPDATE app_user SET profile_visibility = 'private' WHERE profile_public = 0;
