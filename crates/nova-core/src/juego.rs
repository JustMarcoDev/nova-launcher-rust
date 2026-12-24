//! Preparar y lanzar Minecraft, seguir su registro y explicar los cierres.
use crate::bail;
use crate::datos;
use crate::diagnostico::diagnosticar;
use crate::error::{Error, Result};
use crate::microsoft::Sesion;
use crate::registro::Conversor;
use crate::sistema::{self, orden};
use crate::versiones::{reglas, Lista, Rasgos};
use crate::{candado, cuentas, errores, java, Core, Ventana};
use serde_json::{json, Map, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// «Optimizar el juego»: recolector G1 afinado para menos tirones.
const JVM_OPT: &[&str] = &[
    "-XX:+UseG1GC", "-XX:+ParallelRefProcEnabled", "-XX:MaxGCPauseMillis=130", "-XX:+UnlockExperimentalVMOptions", "-XX:+DisableExplicitGC",
    "-XX:G1NewSizePercent=28", "-XX:G1MaxNewSizePercent=45", "-XX:G1HeapRegionSize=16M", "-XX:G1ReservePercent=20", "-XX:G1HeapWastePercent=5",
    "-XX:G1MixedGCCountTarget=4", "-XX:InitiatingHeapOccupancyPercent=15", "-XX:G1MixedGCLiveThresholdPercent=90", "-XX:G1RSetUpdatingPauseTimePercent=5",
    "-XX:SurvivorRatio=32", "-XX:MaxTenuringThreshold=1", "-XX:+PerfDisableSharedMem", "-XX:+UseStringDeduplication", "-Xshare:auto", "-Dsun.java2d.noddraw=true",
];
const JVM_RENDIMIENTO: &[&str] = &["-XX:+UseG1GC", "-XX:+UnlockExperimentalVMOptions", "-XX:+DisableExplicitGC", "-XX:+ParallelRefProcEnabled", "-XX:+UseStringDeduplication"];
const JVM_TIRONES: &[&str] = &[
    "-XX:+UseG1GC", "-XX:+ParallelRefProcEnabled", "-XX:MaxGCPauseMillis=200", "-XX:+UnlockExperimentalVMOptions", "-XX:+DisableExplicitGC", "-XX:G1NewSizePercent=30",
    "-XX:G1MaxNewSizePercent=40", "-XX:G1HeapRegionSize=8M", "-XX:G1ReservePercent=20", "-XX:G1HeapWastePercent=5", "-XX:G1MixedGCCountTarget=4",
    "-XX:InitiatingHeapOccupancyPercent=15", "-XX:G1MixedGCLiveThresholdPercent=90", "-XX:G1RSetUpdatingPauseTimePercent=5", "-XX:SurvivorRatio=32", "-XX:+PerfDisableSharedMem", "-XX:MaxTenuringThreshold=1",
];

#[derive(Debug, Clone, Default)]
pub struct Pedido {
    pub id: String,
    pub mundo: Option<String>,
    /// Dirección «servidor[:puerto]».
    pub servidor: Option<String>,
    /// Nombre con el que se guardó ese servidor.
    pub servidor_nombre: String,
    pub reintento: bool,
    /// Modo seguro: sin el menú de Nova.
    pub seguro: bool,
    pub extra: Vec<String>,
    /// Sin reabrir el juego si falla.
    pub sin_recuperar: bool,
}

pub struct Ajustes<'a> {
    pub root: &'a Path,
    pub dir: &'a Path,
    pub ram_gb: u64,
    pub ancho: u64,
    pub alto: u64,
    pub completa: bool,
    pub java: u32,
    pub extra_jvm: Vec<String>,
    pub mundo: Option<&'a str>,
    pub servidor: Option<&'a str>,
}

/// Desde 1.20 se puede entrar directo a un mundo o servidor con «quick play».
pub fn quick_play(ficha: &Value) -> bool {
    ficha["arguments"]["game"].to_string().contains("quickPlayPath")
}
/// Lo mismo a partir del número de versión, para cuando aún no se ha descargado la ficha.
pub fn quick_play_mc(mc: &str) -> bool {
    let n: Vec<u32> = mc.split(['.', '-', 'w', ' ']).map(|x| x.trim_end_matches(char::is_alphabetic).parse().unwrap_or(0)).collect();
    match n[0] {
        1 => n.get(1).is_some_and(|x| *x >= 20),
        a => a > 23 || (a == 23 && n.get(1).is_some_and(|w| *w >= 14 || !mc.contains('w'))),
    }
}

/// Línea de argumentos de Java. Función pura: la sesión solo aparece en lo que devuelve.
pub fn argumentos(l: &Lista, s: &Sesion, a: &Ajustes) -> Vec<String> {
    let t = |p: &Path| p.to_string_lossy().into_owned();
    let cp = l.classpath.iter().map(|p| t(p)).collect::<Vec<_>>().join(";");
    let recursos = if l.recursos_en_juego { a.dir.join("resources") } else { l.recursos.clone() };
    let vars: Vec<(&str, String)> = vec![
        ("auth_player_name", s.nombre.clone()), ("version_name", l.id.clone()), ("game_directory", t(a.dir)), ("assets_root", t(&a.root.join("assets"))),
        ("assets_index_name", l.indice.clone()), ("auth_uuid", s.uuid.clone()), ("auth_access_token", s.token.clone()), ("auth_session", format!("token:{}:{}", s.token, s.uuid)),
        ("clientid", String::new()), ("auth_xuid", s.xuid.clone()), ("user_type", if s.microsoft { "msa" } else { "legacy" }.into()), ("version_type", l.ficha["type"].as_str().unwrap_or("release").into()),
        ("user_properties", "{}".into()), ("game_assets", t(&recursos)), ("natives_directory", t(&l.nativos)), ("launcher_name", "nova-launcher-rust".into()),
        ("launcher_version", env!("CARGO_PKG_VERSION").into()), ("classpath", cp), ("classpath_separator", ";".into()), ("library_directory", t(&a.root.join("libraries"))),
        ("resolution_width", a.ancho.to_string()), ("resolution_height", a.alto.to_string()), ("quickPlayPath", t(&a.dir.join("quickPlay").join("nova.json"))),
        ("quickPlaySingleplayer", a.mundo.unwrap_or("").into()), ("quickPlayMultiplayer", a.servidor.unwrap_or("").into()),
    ];
    // una sola pasada: lo que venga dentro de un valor (el nombre de una carpeta, por ejemplo) no se vuelve a sustituir
    let poner = |x: &str| {
        let mut o = String::with_capacity(x.len());
        let mut r = x;
        while let Some(i) = r.find("${") {
            o.push_str(&r[..i]);
            let Some(f) = r[i..].find('}') else { break };
            let k = &r[i + 2..i + f];
            match vars.iter().find(|v| v.0 == k) {
                Some(v) => o.push_str(&v.1),
                None => o.push_str(&r[i..=i + f]),
            }
            r = &r[i + f + 1..];
        }
        o + r
    };
    let qp = quick_play(&l.ficha);
    let rasgos = Rasgos { resolucion: !a.completa, mundo: qp && a.mundo.is_some(), servidor: qp && a.servidor.is_some() };
    let lista = |v: &Value| {
        let mut o = vec![];
        for x in v.as_array().into_iter().flatten() {
            if let Some(x) = x.as_str() {
                o.push(poner(x));
            } else if reglas(&x["rules"], &rasgos) {
                match &x["value"] {
                    Value::String(x) => o.push(poner(x)),
                    Value::Array(y) => o.extend(y.iter().filter_map(Value::as_str).map(&poner)),
                    _ => {}
                }
            }
        }
        o
    };
    let mut o = vec![format!("-Xmx{}G", a.ram_gb.max(1)), "-Xms1G".into()];
    o.extend(a.extra_jvm.iter().cloned());
    // protección frente a Log4Shell para versiones antiguas, además de la configuración de Mojang
    o.push("-Dlog4j2.formatMsgNoLookups=true".into());
    if a.java >= 18 {
        o.extend(["-Dstdout.encoding=UTF-8".into(), "-Dstderr.encoding=UTF-8".into()]);
    }
    o.extend(l.registro.clone());
    let jvm = lista(&l.ficha["arguments"]["jvm"]);
    if !jvm.iter().any(|x| x == "-cp" || x == "-classpath") {
        o.extend([format!("-Djava.library.path={}", t(&l.nativos)), "-cp".into(), poner("${classpath}")]);
    }
    o.extend(jvm);
    o.push(l.ficha["mainClass"].as_str().unwrap_or("").into());
    match l.ficha["minecraftArguments"].as_str() {
        Some(m) => {
            o.extend(m.split_whitespace().map(&poner));
            if !a.completa {
                o.extend(["--width".into(), a.ancho.to_string(), "--height".into(), a.alto.to_string()]);
            }
        }
        None => o.extend(lista(&l.ficha["arguments"]["game"])),
    }
    if a.completa {
        o.push("--fullscreen".into());
    }
    if let (Some(sv), false) = (a.servidor, qp) {
        let (h, p) = sv.rsplit_once(':').unwrap_or((sv, "25565"));
        o.extend(["--server".into(), h.into(), "--port".into(), p.into()]);
    }
    o
}

/// Lo que se sabe de una partida abierta con (o sin) el menú de Nova.
struct Nova {
    activo: bool,
    clave: String,
    /// Clave de la partida en las estadísticas.
    partida: String,
}

struct Registro {
    f: Option<std::fs::File>,
    ruta: PathBuf,
}

impl Core {
    pub fn dir_logs(&self) -> PathBuf {
        self.root.join("logs")
    }
    fn abrir_registro(&self, ins: &Value, java: &Path, ram: u64) -> Registro {
        let d = self.dir_logs();
        let _ = std::fs::create_dir_all(&d);
        let n: String = ins["name"].as_str().unwrap_or("").chars().map(|c| if c.is_ascii_alphanumeric() || ".-_".contains(c) { c } else { '_' }).take(30).collect();
        let ruta = d.join(format!("{}_{n}.log", sistema::sello()));
        let mut f = std::fs::File::options().append(true).create(true).open(&ruta).ok();
        if let Some(f) = &mut f {
            let _ = writeln!(f, "# Nova Launcher Rust {} · {} · Minecraft {} · {} {} · RAM {ram}G · Java {}", env!("CARGO_PKG_VERSION"), ins["name"].as_str().unwrap_or(""), ins["mc"].as_str().unwrap_or(""),
                ins["ld"].as_str().unwrap_or("Vanilla"), ins["loaderVersion"].as_str().unwrap_or(""), errores::sin_usuario(&java.to_string_lossy()));
        }
        let mut v: Vec<String> = datos::nombres(&d).into_iter().filter(|x| x.ends_with(".log")).collect();
        v.sort();
        for x in v.iter().take(v.len().saturating_sub(20)) {
            let _ = std::fs::remove_file(d.join(x));
        }
        Registro { f, ruta }
    }

    /// Descarga e instala todo lo que pide una versión (Java, cargador, librerías y recursos). De una en una: comparten archivos.
    pub fn preparar(&self, mc: &str, ld: &str, lv: &str, java_propio: &str, avance: &(dyn Fn(u64, u64) + Sync)) -> Result<(Lista, PathBuf)> {
        let _g = match self.preparando.try_lock() {
            Ok(g) => g,
            Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner(),
            Err(_) => {
                self.estado("Terminando la preparación…");
                candado(&self.preparando)
            }
        };
        let ficha = self.ficha(mc)?;
        let java = self.java(Core::java_de(&ficha), java_propio)?;
        let id = if crate::cargadores::CARGADORES.contains(&ld) { self.instalar_cargador(ld, mc, lv, &java, avance)? } else { mc.to_string() };
        self.estado("Descargando archivos del juego…");
        Ok((self.preparar_version(mc, &id, avance)?, java))
    }

    /// Lanza una instancia. Vuelve cuando Minecraft ya se ha abierto; el resto se sigue en otro hilo.
    pub fn jugar(self: &Arc<Self>, p: Pedido) -> Value {
        match self.lanzar(&p) {
            Ok(()) => json!({"ok": true}),
            Err(e) => {
                self.progreso(0, 0);
                self.estado(if e.cancelado { "Descarga cancelada".into() } else { format!("Error: {}", e.msg) });
                json!({"ok": false, "error": e.msg})
            }
        }
    }

    fn lanzar(self: &Arc<Self>, p: &Pedido) -> Result<()> {
        let id = p.id.as_str();
        let ins = self.instancia(id)?;
        // entre el clic y el arranque pasan segundos: un doble clic no debe preparar dos veces lo mismo
        let Some(_t) = self.turno(&format!("jugar {id}")) else { bail!("Esta instancia ya se está abriendo") };
        if self.abierta(id) {
            bail!("Esta instancia ya está en ejecución");
        }
        let cfg = self.cfg();
        let s = |v: &Value| v.as_str().unwrap_or("").to_string();
        let (mc, ld) = (s(&ins["mc"]), ins["ld"].as_str().unwrap_or("Vanilla").to_string());
        let dir = self.dir_ins(id);
        std::fs::create_dir_all(&dir)?;
        self.video_inicial(&dir);

        let (_, act) = cuentas::estado(&cfg);
        let nombre = s(&act["name"]);
        let sesion = if act["type"] == "microsoft" {
            match self.renovar_sesion(&act) {
                Ok(x) => x,
                Err(e) if e.http.is_none() && !self.red.en_linea(true) => {
                    self.estado(format!("Sin conexión: se juega en modo offline como {nombre}"));
                    Sesion::offline(&nombre)
                }
                Err(e) if matches!(e.http, Some(400 | 401)) => bail!("La sesión de Microsoft de «{nombre}» caducó. Vuelve a iniciarla desde la cuenta (barra superior)."),
                Err(e) => return Err(e),
            }
        } else {
            Sesion::offline(&nombre)
        };

        let avance = |a, b| self.progreso(a, b);
        let jar = self.elegir_menu(&ins, &mc, &ld, p.seguro);
        let vanilla = ld == "Vanilla" && jar.is_some();
        let propio = [s(&ins["javaPath"]), s(&cfg["javaPath"])].into_iter().find(|x| !x.trim().is_empty()).unwrap_or_default();
        // el menú de Nova entra en una instancia Vanilla con el cargador de Fabric, sin tocar la carpeta de mods
        let con_menu = if vanilla {
            match self.preparar(&mc, "Fabric", "", &propio, &avance) {
                Ok(x) => Some(x),
                Err(e) if e.cancelado => return Err(e),
                Err(e) => {
                    self.log(format!("Nova: no se pudo preparar Fabric; se juega en vanilla normal ({}).\n", e.msg));
                    None
                }
            }
        } else {
            None
        };
        let jar = jar.filter(|_| !vanilla || con_menu.is_some());
        let preparar = || match con_menu {
            Some(ref x) => Ok(x.clone()),
            None => self.preparar(&mc, &ld, ins["loaderVersion"].as_str().unwrap_or(""), &propio, &avance),
        };
        let (lista, exe) = match preparar() {
            Err(e) if !e.cancelado && e.http.is_none() && self.red.en_linea(true) => {
                self.estado("Reintentando la descarga…");
                self.log(format!("Reintentando tras un fallo al preparar el juego ({}).\n", e.msg));
                preparar()?
            }
            r => r?,
        };
        if ld == "Fabric" && self.asegurar_fabric_api(&ins).unwrap_or(false) {
            self.log(format!("Fabric API instalada automáticamente para Minecraft {mc}.\n"));
        }

        let ram = ins["ram"].as_f64().filter(|r| *r > 0.0).or(cfg["ram"].as_f64()).unwrap_or(4.0).round().clamp(1.0, 64.0) as u64;
        let mayor = java::version_de(&exe);
        let mut extra: Vec<String> = match ins["jvmPreset"].as_str() {
            Some("rendimiento") => JVM_RENDIMIENTO,
            Some("tirones") => JVM_TIRONES,
            _ if cfg["optimize"] != false => JVM_OPT,
            _ => &[],
        }.iter().map(|x| x.to_string()).collect();
        // objetos más pequeños en Java 25 o posterior; si esta instancia falló con ellos, no se vuelve a probar
        let compactos = mayor >= 25 && ins["gcOff"] != true;
        if compactos {
            extra.push("-XX:+UseCompactObjectHeaders".into());
        }
        let clave = crate::marcas::clave();
        if let Some(j) = &jar {
            extra.extend(self.preparar_nova(j, &mc, &ld, &act, &clave, &p.extra));
        }
        let mios = self.mis_servidores();
        let _ = crate::servidores::anadir(&dir, &mios.iter().map(|s| (s.0.clone(), if s.2 == 25565 { s.1.clone() } else { format!("{}:{}", s.1, s.2) })).collect::<Vec<_>>());
        self.elegir_grafica(&exe, ins["gpu"] == "high");
        if lista.recursos_en_juego {
            let r = dir.join("resources");
            datos::copiar_carpeta(&lista.recursos, &r, &|x| lista.recursos.join(x).is_dir() || !r.join(x).exists())?;
        }
        let n = |v: &Value, d| v.as_u64().filter(|x| (200..=16000).contains(x)).unwrap_or(d);
        let args = argumentos(&lista, &sesion, &Ajustes {
            root: &self.root, dir: &dir, ram_gb: ram, ancho: n(&cfg["width"], 1280), alto: n(&cfg["height"], 720), completa: cfg["fullscreen"] == true, java: mayor,
            extra_jvm: extra, mundo: p.mundo.as_deref(), servidor: p.servidor.as_deref(),
        });
        let desde = datos::ahora_ms();
        let reg = self.abrir_registro(&ins, &exe, ram);
        self.log(format!("── {} · Minecraft {mc} · {ld} · {nombre} ──\n", s(&ins["name"])));
        let hijo = orden(&exe).args(&args).current_dir(&dir).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| Error::from(e).con("No se pudo iniciar Minecraft"))?;
        candado(&self.abiertas).insert(id.into(), hijo.id());
        if cfg["gamePrio"] == "above" {
            sistema::subir_prioridad(hijo.id());
        }
        let sv = p.servidor.as_deref().map(|h| (p.servidor_nombre.as_str(), h));
        let con = match (jar.is_some(), ld.as_str()) { (true, "Vanilla") => "Nova".to_string(), (true, l) => format!("{l} + Nova"), (_, l) => l.to_string() };
        self.empieza_overlay(&nombre, &mc, &con, sv);
        // con el modo streamer no se enseña el servidor
        let en = sv.filter(|_| cfg["streamer"] != true).map(|(n, h)| format!("En {} · {mc}", if n.is_empty() { h } else { n }));
        self.actividad(json!({"details": en.unwrap_or(format!("Jugando a Minecraft {mc}")), "state": format!("{con} · Nova Launcher"), "timestamps": {"start": desde / 1000}}));
        if ins["bench"] != true {
            self.empezar_clips(id, hijo.id());
        }
        let partida = if ins["bench"] == true { String::new() } else { self.empieza_partida(&ins, sv.map_or("", |(n, h)| if n.is_empty() { h } else { n })) };
        let _ = self.actualizar_instancia(id, Map::from_iter([("lastPlayed".to_string(), json!(desde))]));
        self.progreso(0, 0);
        self.host.emitir("running", json!(1));
        self.estado("Minecraft en ejecución");
        if cfg["closeOnLaunch"] == true {
            self.host.ventana(Ventana::Ocultar);
        } else if cfg["gameMode"] != false && cfg["conOpen"] == false {
            self.host.ventana(Ventana::Minimizar);
        }
        let (c, p) = (self.clone(), p.clone());
        let nova = Nova { activo: jar.is_some(), clave, partida };
        std::thread::spawn(move || c.seguir(hijo, ins, p, reg, desde, compactos, sesion.token, nova));
        Ok(())
    }

    /// Lee la salida del juego hasta que se cierra.
    #[allow(clippy::too_many_arguments)]
    fn seguir(self: Arc<Self>, mut hijo: Child, ins: Value, p: Pedido, mut reg: Registro, desde: u64, compactos: bool, secreto: String, nova: Nova) {
        let t0 = Instant::now();
        let (tx, rx) = channel::<String>();
        if let Some(o) = hijo.stdout.take() {
            leer_lineas(o, tx.clone());
        }
        if let Some(o) = hijo.stderr.take() {
            leer_lineas(o, tx.clone());
        }
        drop(tx);
        let mut cola: Vec<String> = vec![];
        let mut conv = Conversor::default();
        let mut lote = String::new();
        let mut cambio = false;
        let mut revisar = Instant::now();
        loop {
            if revisar.elapsed() > Duration::from_secs(30) {
                revisar = Instant::now();
                self.revisar_pronto();
            }
            let r = rx.recv_timeout(Duration::from_millis(40));
            let ls = match &r {
                Ok(l) => conv.linea(l),
                Err(RecvTimeoutError::Disconnected) => conv.fin(),
                Err(RecvTimeoutError::Timeout) => vec![],
            };
            for l in ls {
                let l = tapar(l, &secreto);
                if let Some((a, d)) = crate::marcas::leer(&l, &nova.clave) {
                    cambio |= self.orden_del_juego(&p.id, a, d);
                    continue;
                }
                self.linea_overlay(&l, &p.id);
                lote.push_str(&l);
                lote.push('\n');
                cola.push(l);
            }
            if cola.len() > 500 {
                cola.drain(..200);
            }
            // se envía por lotes: un arranque con mods escribe miles de líneas por segundo
            if !lote.is_empty() && (r.is_err() || lote.len() > 16_000) {
                if let Some(f) = &mut reg.f {
                    let _ = f.write_all(lote.as_bytes());
                }
                self.log(std::mem::take(&mut lote));
            }
            if matches!(r, Err(RecvTimeoutError::Disconnected)) {
                break;
            }
        }
        let code = hijo.wait().ok().and_then(|s| s.code());
        self.al_cerrar(&ins, p, code, cola, &reg.ruta, desde, t0.elapsed(), compactos, nova, cambio);
    }

    #[allow(clippy::too_many_arguments)]
    fn al_cerrar(self: &Arc<Self>, ins: &Value, p: Pedido, code: Option<i32>, cola: Vec<String>, reg: &Path, desde: u64, duro: Duration, compactos: bool, nova: Nova, cambio: bool) {
        let id = p.id.clone();
        candado(&self.abiertas).remove(&id);
        self.parar_clips(&id);
        if nova.activo {
            self.guardar_menu();
        }
        if !nova.partida.is_empty() {
            self.acaba_partida(&nova.partida, duro.as_millis() as u64);
        }
        if !self.alguna_abierta() {
            self.acaba_overlay();
            self.actividad(Value::Null);
        }
        self.revisar_pronto();
        self.programar_copias(Duration::from_secs(4));
        let antes = self.instancia(&id).ok().and_then(|i| i["playMs"].as_u64()).unwrap_or(0);
        let _ = self.actualizar_instancia(&id, Map::from_iter([("playMs".to_string(), json!(antes + duro.as_millis() as u64)), ("lastPlayed".into(), json!(datos::ahora_ms()))]));
        let quedan = self.alguna_abierta();
        self.host.emitir("running", json!(u8::from(quedan)));
        if cambio {
            // «Cambiar de usuario» dentro del juego: se vuelve a abrir la misma instancia con la otra cuenta
            std::thread::sleep(Duration::from_millis(700));
            self.jugar(Pedido { reintento: false, mundo: None, servidor: None, ..p });
            return;
        }
        let fallo = code != Some(0) && !cola.is_empty() && !p.sin_recuperar;
        if fallo && compactos && !p.reintento && duro < Duration::from_secs(30) {
            let _ = self.actualizar_instancia(&id, Map::from_iter([("gcOff".to_string(), json!(true))]));
            self.estado("Se cerró al arrancar con las opciones nuevas de Java: se vuelve a las de siempre");
            std::thread::sleep(Duration::from_millis(700));
            self.jugar(Pedido { reintento: true, ..p });
            return;
        }
        if fallo && nova.activo && !p.seguro && duro < Duration::from_secs(45) {
            self.informe("nova-menu", &Error::new("El menú de Nova falló al arrancar"), "abrir el juego", &[("Minecraft", ins["mc"].as_str().unwrap_or("")), ("Registro", &cola[cola.len().saturating_sub(40)..].join("\n"))]);
            self.estado("El menú de Nova falló al arrancar: se abre Minecraft sin él");
            self.notificar("El menú de Nova falló al arrancar", "Se abre Minecraft sin él");
            std::thread::sleep(Duration::from_millis(700));
            self.jugar(Pedido { seguro: true, ..p });
            return;
        }
        self.estado(if fallo { "Minecraft se cerró con un error" } else { "Minecraft cerrado" });
        if !quedan || fallo {
            self.host.ventana(Ventana::Mostrar);
        }
        if fallo {
            let d = diagnosticar(&cola, code);
            let cr = self.dir_ins(&id).join("crash-reports");
            let informe = datos::nombres(&cr).into_iter().filter(|x| x.starts_with("crash-") && x.ends_with(".txt")).map(|x| cr.join(x)).map(|f| (datos::mtime_ms(&f), f)).filter(|x| x.0 + 5000 >= desde).max();
            self.host.emitir("crash", json!({
                "id": id, "name": ins["name"], "mc": ins["mc"], "ld": ins["ld"].as_str().unwrap_or("Vanilla"), "code": code, "help": errores::ayuda_de(d["id"].as_str().unwrap_or("")),
                "tail": cola[cola.len().saturating_sub(40)..], "file": reg.to_string_lossy(), "report": informe.map(|x| x.1.to_string_lossy().into_owned()).unwrap_or_default(), "cause": d,
            }));
            self.notificar("Minecraft se cerró con un error", d["t"].as_str().unwrap_or(""));
        }
    }

    /// El `.jar` del menú de Nova si esta partida lo lleva; explica en la consola por qué no.
    fn elegir_menu(&self, ins: &Value, mc: &str, ld: &str, seguro: bool) -> Option<PathBuf> {
        if seguro || ins["noNova"] == true {
            self.log(format!("Nova: modo seguro, se juega sin el menú de Nova ({} normal).\n", if ld == "Vanilla" { "Minecraft" } else { ld }));
            return None;
        }
        if ld != "Vanilla" && ld != "Fabric" {
            self.log(format!("Nova: el menú de Nova solo está disponible en Nova y Fabric; {ld} usa el menú normal.\n"));
            return None;
        }
        if !crate::nova::VERSIONES.contains(&mc) {
            self.log("Nova: el menú de Nova solo está disponible en Minecraft 1.20 a 26.3; esta versión usa el menú normal.\n");
            return None;
        }
        self.ordenar_nova();
        let j = self.mod_para(mc);
        self.log(if j.is_some() { "Nova: menú de Nova activado.\n" } else { "Nova: el menú de Nova no se pudo activar; se juega con el menú normal.\n" });
        j
    }
    /// Algo que se pide desde el menú de Nova, dentro del juego. Devuelve si hay que volver a abrirlo con otra cuenta.
    fn orden_del_juego(self: &Arc<Self>, id: &str, a: &str, d: &str) -> bool {
        let captura = |que: &str| {
            if let Err(e) = self.con_captura(id, d, que) {
                self.log(format!("Nova: {}\n", e.msg));
            }
        };
        let c = self.clone();
        match a {
            "SHOTNEW" => {
                self.host.emitir("shot:new", json!({"id": id, "file": d}));
                self.revisar_pronto();
            }
            "SHOTCOPY" => captura("copiar"),
            "SHOTVIEW" => captura("carpeta"),
            "SHOTOPEN" => captura("abrir"),
            "PICKBG" => {
                let d = d.to_string();
                std::thread::spawn(move || {
                    if c.elegir_fondos(Some(d.as_str()).filter(|d| !d.is_empty())).is_ok_and(|l| !l.is_empty()) {
                        c.logro("bgAdded", 1);
                        std::thread::sleep(Duration::from_millis(1600));
                        c.convertir_fondos();
                    }
                });
            }
            "GETBG" => {
                let d = d.to_string();
                std::thread::spawn(move || c.pedir_fondo(&d));
            }
            "OPENDIR" => drop(self.host.abrir_carpeta(&self.dir_fondos())),
            "OPENMODS" => {
                let m = self.dir_ins(id).join("mods");
                let _ = std::fs::create_dir_all(&m);
                let _ = self.host.abrir_carpeta(&m);
            }
            "SWITCH" => {
                let (l, act) = cuentas::estado(&self.cfg());
                if act["id"] == d || !l.iter().any(|x| x["id"] == d) {
                    return false;
                }
                if let Ok(v) = cuentas::cambiar(self, d) {
                    self.host.emitir("acc:switched", v);
                    self.estado("Cambiando de usuario…");
                    let id = id.to_string();
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_millis(250));
                        c.cerrar_juego(&id);
                    });
                    return true;
                }
            }
            "SETTINGS" => {
                self.host.ventana(Ventana::Mostrar);
                self.host.emitir("nav", json!("set"));
            }
            "SHOW" => self.host.ventana(Ventana::Mostrar),
            "BENCH" => {
                if let Ok(j) = serde_json::from_str(d) {
                    self.resultado_banco(id, &j);
                }
            }
            "CLIP" => self.guardar_clip(id),
            _ => {}
        }
        false
    }
    /// Cierra el Minecraft que abrió el launcher en una instancia.
    pub(crate) fn cerrar_juego(&self, id: &str) {
        if let Some(p) = candado(&self.abiertas).get(id) {
            sistema::terminar(*p);
        }
    }

    /// Primer arranque de una instancia (sin options.txt): vídeo adaptado al PC. Solo esta vez.
    fn video_inicial(&self, dir: &Path) {
        let f = dir.join("options.txt");
        if f.exists() {
            return;
        }
        let v = sistema::video_inicial(sistema::ram_total_gb(), &sistema::graficas());
        let t: String = v.as_object().into_iter().flatten().map(|(k, x)| format!("{k}:{x}\n")).collect();
        if std::fs::write(f, t).is_ok() {
            self.log("Ajustes de vídeo adaptados a tu PC (primer arranque de esta instancia).\n");
        }
    }
    fn elegir_grafica(&self, exe: &Path, si: bool) {
        let e = exe.to_string_lossy().into_owned();
        let mut v: Vec<Value> = self.cfg()["gpuSet"].as_array().cloned().unwrap_or_default();
        let esta = v.iter().any(|x| *x == e);
        if si != esta {
            sistema::preferir_dedicada(exe, si);
            v.retain(|x| *x != e);
            if si {
                v.push(json!(e));
            }
            let _ = self.cambiar_cfg(|c| {
                c["gpuSet"] = json!(v);
                Ok(())
            });
        }
    }

    /// Prepara una versión por adelantado, sin abrirla (ajuste «Preparar antes de jugar»).
    pub fn preparar_antes(self: &Arc<Self>, r: &Value) -> Value {
        if self.cfg()["prefetchOn"] != true || self.alguna_abierta() {
            return json!({"skipped": true});
        }
        let (mc, ld, lv) = (r["mc"].as_str().unwrap_or("").to_string(), r["ld"].as_str().unwrap_or("Vanilla").to_string(), r["loaderVersion"].as_str().unwrap_or("").to_string());
        let clave = format!("{mc}|{ld}|{lv}");
        let aviso = {
            let (c, mc, ld) = (self.clone(), mc.clone(), ld.clone());
            move |e: &str, k: &str, v: Value| c.host.emitir("prep", json!({"state": e, "mc": mc, "ld": ld, k: v}))
        };
        if candado(&self.preparadas).contains(&clave) {
            aviso("done", "pct", json!(100));
            return json!({"started": true});
        }
        let c = self.clone();
        std::thread::spawn(move || {
            let Some(_t) = c.turno(&format!("prep {clave}")) else { return };
            if !c.red.en_linea(false) {
                return aviso("offline", "pct", json!(0));
            }
            aviso("start", "pct", json!(0));
            let java = c.cfg()["javaPath"].as_str().unwrap_or("").to_string();
            match c.preparar(&mc, &ld, &lv, &java, &|a, b| aviso("progress", "pct", json!((a * 100 / b.max(1)).min(99)))) {
                Ok(_) => {
                    candado(&c.preparadas).insert(clave.clone());
                    c.estado("Listo para jugar");
                    aviso("done", "pct", json!(100));
                }
                Err(e) => aviso("error", "msg", json!(e.msg)),
            }
        });
        json!({"started": true})
    }
}

/// Las versiones antiguas escriben la sesión en el registro («Session ID is token:…»): no debe llegar ni a la consola ni al archivo.
fn tapar(l: String, secreto: &str) -> String {
    if secreto.len() > 8 && l.contains(secreto) { l.replace(secreto, "[sesión oculta]") } else { l }
}

/// Java 8 escribe con la codificación occidental de Windows, no en UTF-8.
fn texto(b: &[u8]) -> String {
    String::from_utf8(b.to_vec()).unwrap_or_else(|_| b.iter().map(|c| char::from(*c)).collect())
}

fn leer_lineas(r: impl Read + Send + 'static, tx: Sender<String>) {
    std::thread::spawn(move || {
        let mut r = BufReader::new(r);
        let mut b = vec![];
        loop {
            b.clear();
            match r.by_ref().take(1 << 20).read_until(b'\n', &mut b) {
                Ok(0) | Err(_) => return,
                Ok(_) => {
                    if tx.send(texto(&b).trim_end_matches(['\r', '\n']).to_string()).is_err() {
                        return;
                    }
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    fn lista(f: Value) -> Lista {
        Lista { id: "X".into(), ficha: f, classpath: vec!["a.jar".into(), "b.jar".into()], nativos: "nat".into(), indice: "17".into(), recursos: "rec".into(), recursos_en_juego: false, registro: Some("-Dlog4j.configurationFile=c.xml".into()) }
    }
    fn aj<'a>() -> Ajustes<'a> {
        Ajustes { root: Path::new("R"), dir: Path::new("D ${classpath}"), ram_gb: 5, ancho: 1280, alto: 720, completa: false, java: 21, extra_jvm: vec![], mundo: None, servidor: None }
    }
    #[test]
    fn acentos_de_java_8() {
        assert_eq!(texto(b"INFORMACI\xD3N"), "INFORMACIÓN");
        assert_eq!(texto("señal ✓".as_bytes()), "señal ✓");
    }
    #[test]
    fn la_sesion_no_llega_al_registro() {
        let t = "eyJhbGciOi.secreto";
        assert_eq!(tapar(format!("(Session ID is token:{t}:abc)"), t), "(Session ID is token:[sesión oculta]:abc)");
        assert_eq!(tapar("Quedan 0 trozos".into(), "0"), "Quedan 0 trozos");
    }
    #[test]
    fn moderno() {
        let f = json!({"mainClass": "M", "type": "release", "arguments": {
            "jvm": ["-Djava.library.path=${natives_directory}", "-cp", "${classpath}", "-p", "${library_directory}/x${classpath_separator}y"],
            "game": ["--username", "${auth_player_name}", "--gameDir", "${game_directory}", {"rules": [{"action": "allow", "features": {"has_custom_resolution": true}}], "value": ["--width", "${resolution_width}"]},
                {"rules": [{"action": "allow", "features": {"has_quick_plays_support": true}}], "value": ["--quickPlayPath", "${quickPlayPath}"]},
                {"rules": [{"action": "allow", "features": {"is_quick_play_multiplayer": true}}], "value": ["--quickPlayMultiplayer", "${quickPlayMultiplayer}"]}]}});
        let l = lista(f);
        let v = argumentos(&l, &Sesion::offline("Ana"), &aj());
        assert_eq!(v[0], "-Xmx5G");
        assert_eq!(v.iter().filter(|x| *x == "-cp").count(), 1);
        assert!(v.contains(&"a.jar;b.jar".to_string()) && v.contains(&"--width".to_string()));
        assert!(v.contains(&"D ${classpath}".to_string()), "no se sustituye dentro de un valor");
        assert!(!v.contains(&"--quickPlayPath".to_string()));
        let v = argumentos(&l, &Sesion::offline("Ana"), &Ajustes { servidor: Some("s.net"), completa: true, ..aj() });
        assert!(v.contains(&"s.net".to_string()) && v.contains(&"--fullscreen".to_string()) && !v.contains(&"--width".to_string()) && !v.contains(&"--server".to_string()));
    }
    #[test]
    fn antiguo() {
        let l = lista(json!({"mainClass": "M", "minecraftArguments": "--username ${auth_player_name} --userProperties ${user_properties}"}));
        let v = argumentos(&l, &Sesion::offline("Ana"), &Ajustes { servidor: Some("s.net:123"), java: 8, ..aj() });
        assert!(v.contains(&"-cp".to_string()) && v.contains(&"{}".to_string()) && !v.iter().any(|x| x.contains("stdout.encoding")));
        assert_eq!(v[v.len() - 4..], ["--server", "s.net", "--port", "123"]);
    }
    #[test]
    fn versiones_con_quick_play() {
        for (v, s) in [("1.20", true), ("1.21.1", true), ("1.19.4", false), ("26.1", true), ("23w14a", true), ("23w07a", false), ("25w02a", true), ("22w45a", false), ("1.21-pre1", true)] {
            assert_eq!(quick_play_mc(v), s, "{v}");
        }
    }
}
