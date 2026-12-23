//! Prueba de verdad, con internet y con ventana de Minecraft. No toca los datos normales: usa la carpeta que se le dé.
//!
//! `cargo run --release --example probar -- <carpeta> <mc> <Vanilla|Fabric|Forge|NeoForge> [segundos] [solo-preparar]`
use nova_core::{juego::Pedido, Core, Host};
use serde_json::{json, Value};
use std::sync::{atomic::{AtomicU64, Ordering::Relaxed}, Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Default)]
struct Consola {
    ultimo: AtomicU64,
    log: Mutex<String>,
}
impl Host for Consola {
    fn emitir(&self, c: &str, d: Value) {
        match c {
            "log" => self.log.lock().unwrap().push_str(d.as_str().unwrap_or("")),
            "progress" => {
                let p = d["task"].as_u64().unwrap_or(0) * 100 / d["total"].as_u64().unwrap_or(1).max(1);
                if self.ultimo.swap(p / 25, Relaxed) != p / 25 {
                    println!("  {p} %");
                }
            }
            "dq" | "running" => {}
            _ => println!("[{c}] {d}"),
        }
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (dir, mc, ld) = (&a[1], &a[2], &a[3]);
    let seg: u64 = a.get(4).and_then(|x| x.parse().ok()).unwrap_or(60);
    let h = Arc::new(Consola::default());
    let c = Core::abrir(dir.into(), &[], h.clone()).unwrap();
    let t = Instant::now();
    if a.len() > 5 {
        match c.preparar(mc, ld, "", "", &|a, b| c.progreso(a, b)) {
            Ok((l, j)) => println!("LISTO {} · {} librerías · {} · {:?}", l.id, l.classpath.len(), j.display(), t.elapsed()),
            Err(e) => { println!("FALLO: {e}"); std::process::exit(1) }
        }
        return;
    }
    let i = c.agregar_instancia(json!({"name": format!("Prueba {mc} {ld}"), "mc": mc, "ld": ld, "type": "release", "ram": 3}).as_object().unwrap().clone()).unwrap();
    let id = i["id"].as_str().unwrap().to_string();
    let r = c.jugar(Pedido { id: id.clone(), ..Default::default() });
    println!("{r} en {:?}", t.elapsed());
    let t = Instant::now();
    let mut listo = false;
    while c.abierta(&id) && t.elapsed() < Duration::from_secs(seg) {
        std::thread::sleep(Duration::from_millis(500));
        // Minecraft escribe esto cuando el menú principal ya tiene sonido e imágenes
        let l = h.log.lock().unwrap();
        listo = l.contains("Created: ") || l.contains("Sound engine started") || l.contains("SoundSystem");
        if listo { break; }
    }
    std::thread::sleep(Duration::from_secs(4));
    let vivo = c.abierta(&id);
    let l = h.log.lock().unwrap().clone();
    let ls: Vec<&str> = l.lines().collect();
    println!("--- registro ({} líneas) ---\n{}\n...\n{}", ls.len(), ls[..ls.len().min(6)].join("\n"), ls[ls.len().saturating_sub(6)..].join("\n"));
    println!("RESULTADO: menú={listo} sigue_abierto={vivo} en {:?}", t.elapsed());
    let pid = c.abiertas.lock().unwrap().get(&id).copied();
    if let Some(p) = pid {
        let _ = std::process::Command::new("taskkill").args(["/PID", &p.to_string(), "/F"]).output();
        std::thread::sleep(Duration::from_secs(2));
    }
    std::process::exit(i32::from(!(listo && vivo)));
}
