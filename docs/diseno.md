# Diseño

## Partes

```
app (egui + pintor propio)  ──ipc::atender(canal, dato)──▶  nova-core
                            ◀──trait Host (avisos)──────
```

- **`app`** es la ventana entera. `main.rs` lleva el bucle de Windows, `app.rs` el estado y la navegación, `paginas.rs`, `mas.rs`, `ajustes.rs`, `nova_menu.rs`, `ventanas.rs` y `mas_ventanas.rs` lo que se ve, `controles.rs` las piezas y los temas, `pintor.rs` y `fondo.rs` el dibujo.
- **Todas las peticiones pasan por `ipc::atender`**, que comprueba cada una, igual que cuando la interfaz era una página.
- **`nova-core` no conoce la ventana.** Lo que necesita de ella lo pide con el trait `Host`; las pruebas usan uno de mentira.
- **Hilos normales, sin `async`** en el núcleo. Cada petición va en su hilo y las descargas usan un número fijo de ellos. Para un programa de escritorio basta y se lee mejor.

## Datos

Todo está bajo `%APPDATA%\.nova-rust` (o `NOVA_RUST_DIR`):

| Ruta | Contenido |
|---|---|
| `perfiles.json`, `perfiles/<id>/config.json` | Perfiles y ajustes de cada uno, con sus cuentas |
| `instances.json`, `instances/<id>/` | Lista de instancias y carpeta de juego de cada una |
| `versions/`, `libraries/`, `assets/`, `java/` | Archivos de Minecraft, comunes a todas las instancias |
| `nova/` | Menú de Nova: mod, fondos y sus ajustes |
| `cache/`, `logs/`, `errores/` | Se pueden borrar con el launcher cerrado |

Los archivos JSON se escriben en uno temporal que luego sustituye al bueno, y se guarda la copia anterior (`.bak`): un corte de luz no los deja a medias.

## Seguridad

- **Descargas**: siempre por HTTPS. Los archivos se comprueban con la huella que publica el servidor y no se instalan si no coincide. Los archivos sueltos solo se aceptan de `cdn.modrinth.com`; los de un `.mrpack`, de los servidores que admite ese formato.
- **Menú de Nova**: las huellas de los mods y fondos publicados van en `nova_huellas.rs`. Una lista descargada solo las sustituye si está firmada y es más nueva.
- **Enlaces `nova://`**: se leen con límites de tamaño y solo pueden apuntar a versiones de Modrinth. Siempre se enseña qué trae antes de instalar.
- **Panel para OBS**: escucha solo en `127.0.0.1` y no enseña la IP del servidor si no se pide.
- **Actualización**: el programa nuevo se comprueba con la huella que publica GitHub antes de sustituir al actual.
- **Rutas**: los nombres que vienen de fuera (mods, zips, modpacks) se validan antes de tocar el disco. Nada se escribe fuera de su carpeta.
- **Sesiones**: cifradas con DPAPI, que las ata al usuario de Windows. La interfaz solo recibe nombre y tipo de cuenta, y se tapan en la salida del juego antes de mostrarla o guardarla.
- **PIN de perfil**: evita abrir el perfil de otra persona desde el launcher. No cifra los archivos, y así lo dice la aplicación.

## Decisiones

- **Carpeta de datos propia.** Compartir `.nova` con el original arriesgaría datos en uso por dos programas con formatos que irán cambiando. A cambio, hay que copiar las instancias una vez.
- **Identificador de Microsoft propio.** Usar el del launcher oficial de Minecraft sería hacerse pasar por él.
- **Sin descargas incluidas.** El original lleva dentro una copia de Fabric; aquí todo se descarga del servidor oficial de cada proyecto.
- **Cerrar con Minecraft abierto** oculta la ventana y el launcher termina cuando acaba el juego. Así se apunta el tiempo jugado y se puede explicar un cierre con error.

## Interfaz nativa

- **Se dibuja por software, sin OpenGL ni Direct3D.** Una ventana vacía con OpenGL ya ocupaba 92 MB, casi todo del controlador de la tarjeta gráfica. egui decide qué se ve y `pintor.rs` lo pasa a píxeles.
- **Solo se dibuja cuando algo cambia**, y solo la zona que cambia (`pintor::cambios`). Con la ventana quieta fuera de Inicio, no se dibuja nada.
- **El agujero negro es de tablas.** Qué punto del disco cae en cada píxel se calcula una vez; al girar solo se leen tablas y se repinta su caja. Se mueve solo en Inicio.
- **Lo que tarda va en otro hilo** (`App::tarea`, `App::pide`, `App::espera`) y despierta a la ventana al terminar. Los archivos pequeños se leen en el acto.
- **Las listas son virtuales**: solo se componen las filas que se ven, y por eso no hay límite de versiones mostradas.
- **Accesibilidad**: los controles se publican con AccessKit para los lectores de pantalla.
- **Qué cambia respecto a la interfaz web**: no hay animación de entrada ni desenfoque de cristal; las estrellas no parpadean; las cuentas sin conexión muestran su inicial en vez de una cara.
