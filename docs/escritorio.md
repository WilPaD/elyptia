# App de escritorio

La primera vez pregunta **dónde viven tus tareas**:

- **En este equipo**: la app ejecuta Elyptia por dentro, entra sola (sin contraseña) y guarda los
  datos en `~/.local/share/elyptia/elyptia.db`.
- **Mi servidor**: escribe su dirección (`https://elyptia.tudominio.com` o `192.168.1.10:3000`) y
  entra con tu cuenta.

Se cambia en el menú **Elyptia › Cambiar de servidor…**. Para pasar a un servidor lo que tienes en este
equipo: **Elyptia › Mover mis datos a un servidor…** (copia todo a tu cuenta del servidor con un token; aquí
no se borra nada). Los ajustes de la app están en
`~/.config/io.github.wilpad.Elyptia/settings.json`.

Hasta diciembre de 2026 el proyecto se llamaba «Orbita». Al actualizar, la base
(`~/.local/share/orbita`), los ajustes de la CLI y de la app, y lo guardado en el navegador
(preferencias, cambios sin conexión, copias de los docs) pasan solos al nombre nuevo. Los tokens
`orb_…` y las copias exportadas antes siguen valiendo.

- **Captura rápida**: `Ctrl+Shift+Espacio` abre una ventanita para crear una tarea con una línea.
  En GNOME con Wayland los atajos globales no funcionan desde las apps: crea uno en *Ajustes ›
  Teclado › Atajos personalizados* con el comando `elyptia-desktop --capture` (si la app ya está
  abierta, solo muestra la ventana).
- **Bandeja del sistema**: abrir, captura rápida y salir (en GNOME necesita la extensión
  *AppIndicator*). El icono es claro u oscuro según el panel (o el que elijas en **Elyptia › Icono de
  la bandeja**).
- **Segundo plano**: al cerrar la ventana, la app sigue abierta para que lleguen los recordatorios;
  vuelve desde la bandeja o abriendo Elyptia otra vez. Para salir: **Elyptia › Salir**, o desactiva
  **Elyptia › Seguir en segundo plano al cerrar**.
- **Recordatorios**: en el modo «en este equipo» llegan como notificaciones del sistema mientras la
  app está abierta (también en segundo plano).
