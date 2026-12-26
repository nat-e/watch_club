-- Whether the job's kind was unique when it was queued
ALTER TABLE jobs ADD COLUMN is_unique boolean NOT NULL DEFAULT false;

-- Keeps a unique job from being queued while the same one waits or runs
CREATE UNIQUE INDEX jobs_unique_unfinished ON jobs (kind, args)
WHERE is_unique AND state IN ('available', 'executing');
