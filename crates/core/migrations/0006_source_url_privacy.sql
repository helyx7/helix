-- ICS feed URLs are secrets (Moodle and Outlook put an access token in them).
--
-- Older builds copied the feed URL into every imported item and could store
-- network errors that quoted it. Remove those copies; the URL now lives only
-- in sources.config and is never returned by the API.

UPDATE items SET url = NULL
WHERE url IS NOT NULL
  AND source_id IN (SELECT id FROM sources WHERE kind = 'ics')
  AND url = (SELECT json_extract(s.config, '$.url') FROM sources s WHERE s.id = items.source_id);

UPDATE sources SET last_error = 'erreur réseau (détail masqué)'
WHERE last_error LIKE '%://%';

UPDATE sync_runs SET error = 'erreur réseau (détail masqué)'
WHERE error LIKE '%://%';
