-- A book whose chapters nobody has counted is read by the page: its length
-- is known, its chapters are not. One row of `chapter_read` stays one
-- chapter or issue; for a book read by the page it is one sitting,
-- `chapter` the page reached and `span` how many pages that was. A book
-- with its chapters counted (`episode_count`) goes on by the chapter.
ALTER TABLE chapter_read ADD COLUMN span INTEGER NOT NULL DEFAULT 1;

-- Chapters noted in a book with no chapter count become pages, twelve to a
-- chapter (`catalog::PAGES_A_CHAPTER`), never past the book's end.
UPDATE chapter_read
   SET span = 12,
       chapter = MAX(12, MIN(chapter * 12,
           COALESCE((SELECT NULLIF(t.pages, 0) FROM title t WHERE t.id = chapter_read.title_id),
                    chapter * 12)))
 WHERE title_id IN (SELECT id FROM title WHERE kind = 'book' AND COALESCE(episode_count, 0) = 0);

UPDATE library_entry
   SET progress = MIN(progress * 12,
           COALESCE((SELECT NULLIF(t.pages, 0) FROM title t WHERE t.id = library_entry.title_id),
                    progress * 12))
 WHERE progress > 0
   AND title_id IN (SELECT id FROM title WHERE kind = 'book' AND COALESCE(episode_count, 0) = 0);

-- One finished is read to its last page.
UPDATE library_entry
   SET progress = (SELECT t.pages FROM title t WHERE t.id = library_entry.title_id)
 WHERE status = 'completed'
   AND title_id IN (SELECT id FROM title WHERE kind = 'book' AND pages > 0
                                           AND COALESCE(episode_count, 0) = 0);
