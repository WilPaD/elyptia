# Seguridad

- Contraseñas con Argon2id; sesiones y tokens guardados solo como SHA-256.
- Cookie de sesión `HttpOnly`, `SameSite=Lax` (y `Secure` detrás de HTTPS); los cambios con
  cookie exigen la cabecera `X-Requested-With: elyptia` (protección CSRF).
- Cinco inicios de sesión fallidos bloquean el usuario 30 s, el doble cada vez (máx. 15 min).
- Cada usuario solo ve los espacios de trabajo de los que es miembro; los datos de otro workspace
  no se mezclan ni por API, MCP, CLI ni caché sin conexión. Dentro de un workspace solo ve los
  espacios asignados (los propietarios y administradores ven todos).
- Roles de workspace (`owner`, `admin`, `member`), roles de espacio (`owner`, `editor`), permisos
  concedibles (`permission_grants`) y grupos de usuarios; las comprobaciones se aplican de forma
  centralizada en el servidor (`has_permission` / `require_permission`). Lo ajeno responde 404.
- El MCP por HTTP solo acepta tokens, y cada token se revoca por separado.
- Los tokens pueden ser de solo lectura, limitados a espacios y con caducidad; uno limitado no puede
  gestionar la cuenta ni crear otros tokens.
- El WebSocket de los docs solo acepta conexiones de la propia Elyptia (cabecera `Origin`).
- Las invitaciones (del espacio de trabajo o de un espacio concreto) son enlaces de un solo uso que
  caducan; solo se guarda su hash. No hay registro abierto: solo se entra con una invitación o con
  una cuenta creada en el servidor.
- Lo guardado sin conexión (IndexedDB) se borra del dispositivo al cerrar sesión.
