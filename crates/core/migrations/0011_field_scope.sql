-- Campos personalizados de una lista o de una carpeta (sin ninguna: de todo el espacio).
ALTER TABLE custom_fields ADD COLUMN list_id INTEGER REFERENCES lists(id) ON DELETE CASCADE;
ALTER TABLE custom_fields ADD COLUMN folder_id INTEGER REFERENCES folders(id) ON DELETE CASCADE;
