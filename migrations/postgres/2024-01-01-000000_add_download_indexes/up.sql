CREATE INDEX IF NOT EXISTS idx_download_build_id ON download(build_id);
CREATE INDEX IF NOT EXISTS idx_download_build_id_date ON download(build_id, date);
