-- The day a title's page last said something new (its name, synopsis, date
-- or pictures), for the sitemap's lastmod. NULL until that is known: a title
-- read again with nothing new keeps what it had.
ALTER TABLE title ADD COLUMN page_changed_at TEXT;
