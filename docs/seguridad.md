# Seguridad

- Contraseñas con Argon2id; sesiones y tokens guardados solo como SHA-256.
- Cookie de sesión `HttpOnly`, `SameSite=Lax` (y `Secure` detrás de HTTPS); los cambios con
  cookie exigen la cabecera `X-Requested-With: elyptia` (protección CSRF).
- Cinco inicios de sesión fallidos bloquean el usuario 30 s, el doble cada vez (máx. 15 min).
- Cada usuario solo ve los espacios de los que es miembro; lo ajeno responde 404.
- El MCP por HTTP solo acepta tokens, y cada token se revoca por separado.
- Los tokens pueden ser de solo lectura, limitados a espacios y con caducidad; uno limitado no puede
  gestionar la cuenta ni crear otros tokens.
- El WebSocket de los docs solo acepta conexiones de la propia Elyptia (cabecera `Origin`).
- Las invitaciones (Espacio › Miembros) son enlaces de un solo uso que caducan; solo se guarda su
  hash. No hay registro abierto: solo se entra con una invitación o con una cuenta creada en el
  servidor.
- Lo guardado sin conexión (IndexedDB) se borra del dispositivo al cerrar sesión.
