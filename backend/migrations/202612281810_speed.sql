-- Whether an undated episode is out asks for a later one that has aired. With
-- only the primary key to go by, that read a show's whole list for each of
-- its episodes: most of a second for a long soap, on every page that counts
-- episodes. This holds the dated ones by day, so the answer is one step.
CREATE INDEX idx_episode_dated
    ON episode (title_id, air_date DESC, season_number, episode_number)
 WHERE air_date IS NOT NULL;

-- A title's provider ids include those of the titles merged into it, and
-- finding those read the whole title table each time: on every title page,
-- and once per title of an export, which never finished for a large library.
CREATE INDEX idx_title_merged ON title (merged_into) WHERE merged_into IS NOT NULL;

-- A search looks for studios by a word of their name, which read every cast
-- there is: this holds the studios alone, with all that search shows.
CREATE INDEX idx_title_person_studio
    ON title_person (tmdb_id, name, profile_path) WHERE role = 'studio';
