# Diseño

## Partes

```
ui (HTML/JS)  ──ipc(canal, dato)──▶  src-tauri  ──▶  nova-core
              ◀──aviso «nova»──────             ◀── trait Host
```

- **La interfaz** es la del Nova Launcher original, adaptada. `ui/js/puente.js` recrea el objeto `window.api` que ya usaba, así que el resto del código apenas cambia y se pueden traer mejoras de un proyecto a otro.
- **Un solo comando**, `ipc`. Todas las peticiones pasan por `ipc::atender`, que comprueba cada una. La página no tiene permisos de archivos, procesos ni red.
- **`nova-core` no conoce Tauri.** Lo que necesita de la ventana lo pide con el trait `Host`; las pruebas usan uno de mentira.
- **Hilos normales, sin `async`** en el núcleo. Cada petición va en su hilo y las descargas usan un número fijo de ellos. Para un programa de escritorio basta y se lee mejor.

## Datos

Todo está bajo `%APPDATA%\.nova-rust` (o `NOVA_RUST_DIR`):

| Ruta | Contenido |
|---|---|
| `perfiles.json`, `perfiles/<id>/config.json` | Perfiles y ajustes de cada uno, con sus cuentas |
| `instances.json`, `instances/<id>/` | Lista de instancias y carpeta de juego de cada una |
| `versions/`, `libraries/`, `assets/`, `java/` | Archivos de Minecraft, comunes a todas las instancias |
| `cache/`, `logs/`, `errores/`, `webview/` | Se pueden borrar con el launcher cerrado |

Los archivos JSON se escriben en uno temporal que luego sustituye al bueno, y se guarda la copia anterior (`.bak`): un corte de luz no los deja a medias.

## Seguridad

- **Descargas**: siempre por HTTPS. Los archivos se comprueban con la huella que publica el servidor y no se instalan si no coincide. Los archivos sueltos solo se aceptan de `cdn.modrinth.com`; los de un `.mrpack`, de los servidores que admite ese formato.
- **Rutas**: los nombres que vienen de fuera (mods, zips, modpacks) se validan antes de tocar el disco. Nada se escribe fuera de su carpeta.
- **Sesiones**: cifradas con DPAPI, que las ata al usuario de Windows. La interfaz solo recibe nombre y tipo de cuenta, y se tapan en la salida del juego antes de mostrarla o guardarla.
- **Página**: política de contenido estricta, sin código en línea y sin salir de la dirección local. El texto que llega de internet se escapa antes de pintarlo.
- **PIN de perfil**: evita abrir el perfil de otra persona desde el launcher. No cifra los archivos, y así lo dice la aplicación.

## Decisiones

- **Carpeta de datos propia.** Compartir `.nova` con el original arriesgaría datos en uso por dos programas con formatos que irán cambiando. A cambio, hay que copiar las instancias una vez.
- **Identificador de Microsoft propio.** Usar el del launcher oficial de Minecraft sería hacerse pasar por él.
- **Sin descargas incluidas.** El original lleva dentro una copia de Fabric; aquí todo se descarga del servidor oficial de cada proyecto.
- **`confirm()` no se usa.** El complemento de diálogos de Tauri lo cambia por una versión que devuelve una promesa, y toda pregunta contaría como «sí». Está `preguntar()`, en `ui/js/base.js`.
- **Cerrar con Minecraft abierto** oculta la ventana y el launcher termina cuando acaba el juego. Así se apunta el tiempo jugado y se puede explicar un cierre con error.
