-- Docs dentro de docs (subpáginas) y docs de una lista. Borrar un doc borra sus subpáginas;
-- borrar la lista deja sus docs en el espacio.
ALTER TABLE docs ADD COLUMN parent_id INTEGER REFERENCES docs(id) ON DELETE CASCADE;
ALTER TABLE docs ADD COLUMN list_id INTEGER REFERENCES lists(id) ON DELETE SET NULL;
CREATE INDEX docs_parent_idx ON docs(parent_id);
