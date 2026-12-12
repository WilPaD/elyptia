-- Fase 4.3: estado Yjs de cada doc (edición colaborativa); NULL = se crea desde el JSON.
ALTER TABLE docs ADD COLUMN ydoc BLOB;
