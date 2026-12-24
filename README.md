# Nova Launcher Rust

## [⬇ Descargar para Windows](https://github.com/JustMarcoDev/nova-launcher-rust/releases/latest)

En la página que se abre, baja hasta **Assets** y pulsa el archivo `.exe`.

Launcher de Minecraft: Java Edition para Windows, escrito en Rust. Es la nueva base de [Nova Launcher](https://github.com/JustMarcoDev/nova-launcher): conserva su aspecto y sus funciones, y lo rehace todo en Rust: también la ventana. No usa WebView2, JavaScript ni la tarjeta gráfica.

> **Versión 1.0.1.** Trae las funciones de Nova Launcher 0.2.20-beta.6. Lo que cambia está en [Diferencias con el original](#diferencias-con-el-original).

## Instalar

Baja el `.exe` de [la última versión](https://github.com/JustMarcoDev/nova-launcher-rust/releases/latest) y ábrelo: es un solo archivo para Windows 10 u 11 de 64 bits y no instala nada. No está firmado, así que Windows puede avisar la primera vez.

## Qué hace

- **Vanilla, Fabric, Forge y NeoForge**, desde las primeras versiones de Minecraft hasta la última. El Java que pide cada una se descarga solo.
- **Instancias separadas**, cada una con sus mundos, mods, memoria y opciones. Se pueden duplicar, exportar (`.mrpack` o `.zip`) e importar de otros launchers.
- **Menú de Nova dentro del juego** (Vanilla y Fabric, 1.20 o posterior), con sus ajustes, fondos propios y perfiles del HUD.
- **Mods, modpacks, shaders y texturas de Modrinth y CurseForge** (este último, con tu clave), con sus dependencias y actualizaciones. Antes de jugar avisa de los mods que no son para tu versión, chocan entre sí o necesitan otro.
- **Descargas** que se comprueban, se reanudan si se cortan y se pueden pausar o limitar.
- **Mundos, copias de seguridad, capturas y clips** de los últimos 30 segundos.
- **Servidores** con ping y jugadores, a los que se entra con un botón.
- **Skins y capas, logros, perfil y estadísticas** de juego.
- **Modpacks compartidos con un enlace** `nova://`.
- **Prueba de rendimiento, modo batería, Discord y panel para OBS.**
- **Se actualiza solo** desde las versiones de este repositorio.
- **Perfiles** para varias personas en el mismo PC, con PIN opcional.
- **Consola**, explicación de los cierres con error, diagnóstico del equipo, limpieza de espacio, temas y ocho idiomas.

Tus datos van en `%APPDATA%\.nova-rust`. **No toca la carpeta `.nova` del Nova Launcher original**: puedes tener los dos y copiar tus instancias desde *Instancias → Otros launchers*. Las cuentas no se copian.

## Diferencias con el original

- **El menú de dentro del juego es el mismo mod de Nova Launcher**, en Java: un mod de Minecraft no puede ser Rust. El launcher lo descarga y comprueba su huella SHA-256, que va escrita en el programa.
- **Los clips** se guardan en `.mp4` y sin sonido.
- **Sin estadísticas de uso ni informes automáticos.** En el original están apagados.
- **Los fondos Nebulosa y Earth** se ven en el juego; en la ventana del launcher se muestra el agujero negro.
- **Los modpacks de CurseForge** se abren en su página, igual que en el original.

## Cuentas de Microsoft

Las cuentas sin conexión funcionan sin configurar nada. Para entrar con Microsoft, el launcher necesita su propio identificador de aplicación, y este repositorio no trae ninguno:

1. Registra una aplicación en [Microsoft Entra](https://entra.microsoft.com) para *cuentas personales de Microsoft*. En *Autenticación*, añade la plataforma *Aplicaciones móviles y de escritorio* con la dirección `http://localhost`.
2. Pide a Mojang que la autorice en <https://aka.ms/mce-reviewappid>. Hasta que respondan, el inicio de sesión se detiene en el último paso.
3. Pon el identificador (*Id. de aplicación*) de una de estas dos formas:
   - al compilar, en la variable de entorno `NOVA_MS_CLIENT_ID`;
   - sin recompilar, en un archivo `nova-microsoft.txt` dentro de `%APPDATA%\.nova-rust`.

El identificador no es secreto. La sesión se guarda cifrada con tu usuario de Windows y nunca llega a la interfaz ni a los registros.

> Este inicio de sesión está escrito, pero **no se ha probado con una cuenta real**, porque depende de esa autorización.

## Compilar

Necesitas Windows 10 u 11 de 64 bits y:

- [Rust](https://rustup.rs) 1.94 o posterior;
- las *Herramientas de compilación de Visual Studio* con el componente **Desarrollo para el escritorio con C++** (incluye el SDK de Windows).

```powershell
cargo build --release
```

El programa queda en `target\release\nova-launcher.exe`. Es un solo archivo y no necesita instalar nada en el PC donde se abra.

Si vas a repartir el `.exe`, compílalo con esto: mete dentro la biblioteca de C++, para que abra en cualquier PC, y quita las rutas del tuyo, que llevan tu nombre de usuario.

```powershell
$env:RUSTFLAGS = "-C target-feature=+crt-static --remap-path-prefix=$HOME\.cargo\registry\src=registro"; cargo build --release
```

### Pruebas

```powershell
cargo test
cargo clippy --all-targets
```

`--profile pruebas` optimiza casi igual que `--release` y recompila los cambios en segundos. Con `NOVA_FOTOS` y una carpeta, la prueba de las ventanas guarda además una imagen de cada una:

```powershell
$env:NOVA_FOTOS = "D:\fotos"; cargo test -p nova-launcher --profile pruebas ventanas
```

Hay más pruebas contra los servidores reales de Mojang, los cargadores y Modrinth:

```powershell
cargo test -p nova-core --test internet -- --ignored
```

Para probar el programa sin tocar tus datos, elige otra carpeta con una ruta completa:

```powershell
$env:NOVA_RUST_DIR = "D:\nova-pruebas"; cargo run
```

## Cómo está hecho

| Carpeta | Qué hay |
|---|---|
| `crates/nova-core` | Todo lo que hace el launcher, sin ventana. Es lo que cubren las pruebas. |
| `app` | La ventana y toda la interfaz, con [egui](https://github.com/emilk/egui) y un pintor propio por software. |
| `src-tauri`, `ui` | La interfaz anterior (Tauri, HTML y JavaScript). Ya no se compilan: quedan como referencia. |
| `docs/diseno.md` | Las decisiones de diseño y sus motivos. |

## Privacidad

El launcher no recoge estadísticas ni envía informes. Se conecta a Mojang, Microsoft (solo si usas una cuenta suya), Adoptium para Java, Fabric, Forge, NeoForge, Modrinth y GitHub (menú de Nova y actualizaciones). La pestaña Servidores pregunta a cada servidor si está abierto; CurseForge solo se usa si pones tu clave, y Discord, a través de su programa en tu PC, si no lo desactivas. El panel para OBS solo escucha en tu PC. Las caras de las cuentas se piden a `minotar.net`, que en las de Microsoft recibe el nombre del jugador.

## Avisos

Proyecto de JustMarcoDev, dirigido por Astrion Studio. **No es un producto oficial de Minecraft y no está aprobado por Mojang ni por Microsoft ni asociado a ellos.** Minecraft es una marca de Mojang Synergies AB.

Las bibliotecas de terceros y sus licencias están en [AVISOS-DE-TERCEROS.txt](AVISOS-DE-TERCEROS.txt). Se regenera con `cargo run -p nova-core --example avisos`.

## Licencia

[GPL-3.0](LICENSE). Puedes usar, estudiar, modificar y compartir el programa; si distribuyes una versión modificada, tiene que ser con esta misma licencia y con su código disponible.
