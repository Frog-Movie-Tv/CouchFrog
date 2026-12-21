-- When an administrator took an event away. A watch from before that
-- moment still earns its badge, so removing an event never takes back a
-- badge someone earned on its opening night; a watch after it earns none.
ALTER TABLE event ADD COLUMN removed_at TEXT;
