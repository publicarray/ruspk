-- dedupe download_stat NULL keys and enforce NULLS NOT DISTINCT
-- Same as spkrepo's migration a31d062ef2ac.
DO $ruspk$
BEGIN
IF NOT EXISTS (SELECT 1 FROM alembic_version WHERE version_num = '3f5664905242') THEN
    RETURN;
END IF;

WITH dup AS (
    SELECT package_id, architecture_id, firmware_build,
           target_firmware_build, date,
           min(id) AS keep_id, sum(count) AS total
    FROM download_stat
    GROUP BY package_id, architecture_id, firmware_build,
             target_firmware_build, date
    HAVING count(*) > 1
)
UPDATE download_stat ds
SET count = dup.total
FROM dup
WHERE ds.id = dup.keep_id;

DELETE FROM download_stat ds
USING (
    SELECT package_id, architecture_id, firmware_build,
           target_firmware_build, date, min(id) AS keep_id
    FROM download_stat
    GROUP BY package_id, architecture_id, firmware_build,
             target_firmware_build, date
    HAVING count(*) > 1
) dup
WHERE ds.package_id IS NOT DISTINCT FROM dup.package_id
  AND ds.architecture_id IS NOT DISTINCT FROM dup.architecture_id
  AND ds.firmware_build IS NOT DISTINCT FROM dup.firmware_build
  AND ds.target_firmware_build IS NOT DISTINCT FROM dup.target_firmware_build
  AND ds.date = dup.date
  AND ds.id <> dup.keep_id;
ALTER TABLE download_stat DROP CONSTRAINT uq_download_stat;
ALTER TABLE download_stat ADD CONSTRAINT uq_download_stat UNIQUE NULLS NOT DISTINCT (package_id, architecture_id, firmware_build, target_firmware_build, date);
DROP INDEX IF EXISTS ix_download_stat_package_id;

UPDATE alembic_version SET version_num = 'a31d062ef2ac';
END $ruspk$;
