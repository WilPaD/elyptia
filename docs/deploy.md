# Desplegar Elyptia en un servidor

Elyptia es **un contenedor y un archivo SQLite**. Necesitas Docker y, para usarlo fuera de tu red,
un dominio que apunte al servidor (para HTTPS).

## Con dominio y HTTPS (recomendado)

```sh
git clone <este repositorio> elyptia && cd elyptia
cp compose.example.yml compose.yml
# edita compose.yml: cambia elyptia.example.org por tu dominio
docker compose up -d --build
docker compose logs elyptia
```

En el registro aparece:

```
Sin cuentas todavía. Código de configuración: K7QM-2XPA-9FTR
```

Abre `https://tu-dominio`, escribe ese código y crea tu cuenta. El código cambia con cada arranque
y deja de funcionar en cuanto existe una cuenta: quien llegue antes que tú a un servidor recién
creado no puede reclamarlo sin acceso al registro.

Caddy obtiene y renueva el certificado de Let's Encrypt automáticamente (abre los puertos 80 y 443).

## Sin dominio (solo en tu red)

```sh
docker build -t elyptia .
docker run -d --name elyptia --restart unless-stopped -p 3000:3000 -v elyptia-data:/data elyptia
docker logs elyptia
```

Abre `http://IP-del-servidor:3000`. Sin HTTPS, las contraseñas y tokens viajan sin cifrar: úsalo
solo en una red de confianza (o detrás de una VPN como Tailscale o WireGuard).

## Otro proxy (Nginx, Traefik…)

Redirige todo el tráfico al puerto 3000 del contenedor y envía la cabecera
`X-Forwarded-Proto: https`, para que la cookie de sesión se marque `Secure`. El endpoint MCP
(`/mcp`) responde JSON normal, sin streaming: no necesita configuración especial.

La edición colaborativa de docs usa **WebSocket** (`/api/v1/docs/{id}/ws`): el proxy debe dejar
pasar `Upgrade` y conservar la cabecera `Host` original (se compara con `Origin` para rechazar
conexiones desde otras webs). Caddy lo hace solo; en Nginx:

```nginx
location / {
    proxy_pass http://127.0.0.1:3000;
    proxy_http_version 1.1;
    proxy_set_header Host $host;
    proxy_set_header Upgrade $http_upgrade;
    proxy_set_header Connection $connection_upgrade;   # map $http_upgrade $connection_upgrade { default upgrade; '' close; }
    proxy_set_header X-Forwarded-Proto $scheme;
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
    proxy_read_timeout 1h;
}
```

## Conectar agentes

En la app: **Ajustes › Agentes › Crear token**. Te muestra el comando listo para tu agente
(Claude Code, OpenCode, Codex…), con la dirección de tu servidor. Por ejemplo:

```sh
claude mcp add --transport http elyptia https://tu-dominio/mcp \
  --header "Authorization: Bearer ely_…"
```

## Administración (`docker exec`)

```sh
docker exec -it elyptia elyptia-server user list
docker exec -it elyptia elyptia-server user add ana --name "Ana"   # pide la contraseña
docker exec -it elyptia elyptia-server user passwd wilbert           # y cierra sus sesiones
docker exec elyptia elyptia-server token add wilbert "Script de copias"
docker exec elyptia elyptia-server token list
docker exec elyptia elyptia-server token revoke 3
```

Con Docker Compose, cambia `docker exec elyptia` por `docker compose exec elyptia`.

## Copias de seguridad

- **Desde la app** (administrador): Ajustes › Copia de seguridad › Descargar copia.
- **Programadas** (cron en el servidor):

  ```sh
  docker exec elyptia elyptia-server backup /data/backup-$(date +%F).db
  docker cp elyptia:/data/backup-$(date +%F).db /ruta/de/copias/
  docker exec elyptia rm /data/backup-$(date +%F).db
  ```

Las copias se hacen con `VACUUM INTO`: son consistentes aunque el servidor esté en uso.

**Restaurar**: detén el contenedor, copia la copia de seguridad al volumen como `elyptia.db`
(borrando `elyptia.db-wal` y `elyptia.db-shm`) y vuelve a arrancarlo.

## Actualizar

```sh
git pull
docker compose up -d --build
```

Las migraciones de la base de datos se aplican solas al arrancar. Haz una copia antes de
actualizar.

## Variables de entorno

| Variable | Por defecto (Docker) | |
|---|---|---|
| `ELYPTIA_HOST` | `0.0.0.0` | Dirección de escucha |
| `ELYPTIA_PORT` | `3000` | Puerto |
| `ELYPTIA_DB` | `/data/elyptia.db` | Archivo de la base de datos |
| `RUST_LOG` | `info` | Nivel del registro (`debug`, `warn`…) |
| `TZ` | UTC | Zona horaria (p. ej. `America/Mexico_City`): decide qué es «hoy» para vencidas, recurrencias y sprints |
| `ELYPTIA_PUBLIC_URL` | — | Dirección pública, para los enlaces de los recordatorios en ntfy y Telegram |

## Recordatorios

El servidor revisa cada 20 s los recordatorios vencidos. Siempre llegan a la bandeja; además, cada
persona puede recibirlos por **ntfy** o **Telegram** (Ajustes › Notificaciones). Si el servidor no
tiene salida a Internet, usa un servidor ntfy propio en tu red.

También pueden llegar como **notificaciones push** del navegador o del móvil (Ajustes ›
Notificaciones › «En este dispositivo»), sin cuentas de terceros: el servidor firma los avisos con
su propia clave (VAPID, se crea sola). El navegador solo lo permite con **HTTPS** (o en
`localhost`), y el servidor necesita salida a Internet para llegar al servicio de push del
navegador (Google, Mozilla o Apple).
