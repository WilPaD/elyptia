-- Fase 4.1: tokens con alcance limitado y registro de uso.

-- 1 = solo lectura (la API solo acepta lecturas y el MCP solo herramientas de consulta).
ALTER TABLE api_tokens ADD COLUMN read_only INTEGER NOT NULL DEFAULT 0;
-- Lista JSON de ids de espacio a los que da acceso; NULL = todos los del usuario.
ALTER TABLE api_tokens ADD COLUMN space_ids TEXT;
-- Caducidad opcional (marca de tiempo UTC); NULL = no caduca.
ALTER TABLE api_tokens ADD COLUMN expires_at TEXT;
-- Último uso: dirección IP y cliente (User-Agent).
ALTER TABLE api_tokens ADD COLUMN last_used_ip TEXT;
ALTER TABLE api_tokens ADD COLUMN last_used_agent TEXT;
