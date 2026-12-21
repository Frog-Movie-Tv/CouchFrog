-- The rules for what belongs in an order changed in this release (shorts as
-- extras, studio lines, reboots, revivals, small franchises and their
-- spin-offs). Orders kept before it are worked out again by the worker as it
-- comes to them, instead of keeping the old answer for up to a week (or a
-- month for a title with none). Only the moment each was last worked out
-- moves; what is kept still shows until then.
UPDATE watch_order SET updated_at = '2000-01-01T00:00:00Z';
UPDATE watch_order_member SET checked_at = '2000-01-01T00:00:00Z';
