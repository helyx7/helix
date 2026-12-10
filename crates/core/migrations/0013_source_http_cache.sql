-- Validators of the last successful download of an ICS feed, sent back as
-- If-None-Match / If-Modified-Since so an unchanged feed answers 304.
-- Kept out of `config`, which is unique per source.
ALTER TABLE sources ADD COLUMN http_etag TEXT;
ALTER TABLE sources ADD COLUMN http_last_modified TEXT;
