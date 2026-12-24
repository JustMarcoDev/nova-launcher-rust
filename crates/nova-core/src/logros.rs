//! Logros: qué se ha conseguido, con qué métricas, y avisar en el launcher y dentro del juego.
pub use crate::logros_tabla::{CATEGORIAS, TIPOS};
use crate::logros_tabla::{Logro, AVANCES, LOGROS, PLATINO};
use crate::{candado, datos, nova, sistema, Core};
use serde_json::{json, Map, Value};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

type Avances = HashMap<PathBuf, (u64, Vec<String>)>;
#[derive(Default)]
pub struct Memoria {
    estado: Mutex<Option<Value>>,
    avances: Mutex<Avances>,
}
const HORA: f64 = 3_600_000.0;

fn dia(ms: u64) -> i64 {
    let h = sistema::hora_de(ms);
    sistema::dia(h.0.into(), h.1.into(), h.2.into())
}
fn antigua(v: &str) -> bool {
    let b = v.as_bytes();
    match v.strip_prefix("1.") {
        Some(r) => r.chars().take_while(char::is_ascii_digit).collect::<String>().parse::<u32>().is_ok_and(|n| n <= 13),
        None => b.len() > 1 && (b'a'..=b'c').contains(&b[0]) && b[1].is_ascii_digit(),
    }
}
/// Lo que se sabe por el historial de partidas, más los contadores de acciones.
fn metricas(d: &Value, insts: usize, capturas: u64, contadores: &Value) -> Map<String, Value> {
    let mut m = contadores.as_object().cloned().unwrap_or_default();
    let vacia = vec![];
    let s = d["sessions"].as_array().unwrap_or(&vacia);
    let ms = |x: &Value| x["ms"].as_f64().unwrap_or(0.0).max(0.0);
    let ld: HashSet<&str> = s.iter().map(|x| x["ld"].as_str().unwrap_or("Vanilla")).collect();
    let mc: HashSet<&str> = s.iter().filter_map(|x| x["mc"].as_str()).filter(|x| !x.is_empty()).collect();
    let en_sv: Vec<&Value> = s.iter().filter(|x| x["server"].as_str().is_some_and(|n| !n.is_empty())).collect();
    let dias: BTreeSet<i64> = s.iter().filter_map(|x| x["start"].as_u64()).map(dia).collect();
    let (mut racha, mut mejor, mut ant) = (0, 0, i64::MIN);
    for d in &dias {
        racha = if *d == ant + 1 { racha + 1 } else { 1 };
        ant = *d;
        mejor = mejor.max(racha);
    }
    let mut pon = |k: &str, v: f64| drop(m.insert(k.into(), json!(v)));
    for (k, l) in [("ldVanilla", "Vanilla"), ("ldFabric", "Fabric"), ("ldForge", "Forge"), ("ldNeoForge", "NeoForge")] {
        pon(k, f64::from(u8::from(ld.contains(l))));
    }
    pon("loaders", ["Vanilla", "Fabric", "Forge", "NeoForge"].iter().filter(|l| ld.contains(**l)).count() as f64);
    pon("shots", capturas as f64);
    pon("insts", insts as f64);
    pon("launches", s.len() as f64);
    pon("hours", s.iter().chain(d["before"].as_array().unwrap_or(&vacia)).map(ms).sum::<f64>() / HORA);
    pon("longest", s.iter().map(ms).fold(0.0, f64::max) / HORA);
    pon("versions", mc.len() as f64);
    pon("oldMc", f64::from(u8::from(mc.iter().any(|v| antigua(v)))));
    pon("newMc", f64::from(u8::from(mc.iter().any(|v| v.len() > 3 && v.starts_with('2') && v.as_bytes()[1].is_ascii_digit() && v.as_bytes()[2] == b'.'))));
    pon("serverSessions", en_sv.len() as f64);
    pon("serversDistinct", en_sv.iter().map(|x| x["server"].as_str().unwrap_or("").to_lowercase()).collect::<HashSet<_>>().len() as f64);
    pon("serverHours", en_sv.iter().map(|x| ms(x)).sum::<f64>() / HORA);
    pon("night", s.iter().filter_map(|x| x["start"].as_u64()).filter(|t| (2..5).contains(&sistema::hora_de(*t).3)).count() as f64);
    pon("days", dias.len() as f64);
    pon("streak", f64::from(mejor));
    m
}
fn tengo(m: &Map<String, Value>, k: &str) -> f64 {
    m.get(k).and_then(Value::as_f64).unwrap_or(0.0).max(0.0)
}
fn puntos(t: char) -> u32 {
    TIPOS.iter().find(|x| x.0 == t).map_or(0, |x| x.2)
}
/// Los que se consiguen ahora; el platino, el último y solo si con ellos están todos.
fn nuevos(m: &Map<String, Value>, ya: &Value) -> Vec<&'static str> {
    let mut l: Vec<_> = LOGROS.iter().filter(|d| ya[d.id].is_null() && tengo(m, d.clave) >= f64::from(d.meta)).map(|d| d.id).collect();
    if ya[PLATINO.id].is_null() && LOGROS.iter().all(|d| !ya[d.id].is_null() || l.contains(&d.id)) {
        l.push(PLATINO.id);
    }
    l
}
fn vista(d: &Logro, m: &Map<String, Value>, e: &Value) -> Value {
    let (si, meta) = (!e.is_null(), f64::from(d.meta));
    let tapado = d.secreto && !si;
    let h = if si { meta } else { tengo(m, d.clave).min(meta) };
    json!({"id": d.id, "cat": d.cat, "tier": d.tipo.to_string(), "name": if tapado { "Logro secreto" } else { d.nombre }, "desc": if tapado { "Sigue jugando para descubrirlo" } else { d.texto }, "secret": d.secreto, "got": si, "t": e["t"].as_u64().unwrap_or(0),
        "seen": e["seen"] != false, "have": if tapado { 0.0 } else { h }, "goal": if tapado { 0 } else { d.meta }, "pct": if tapado { 0 } else { (h / meta * 100.0) as u32 }, "pts": puntos(d.tipo)})
}
fn vista_avance(a: &(&str, char, &str, bool), e: &Value) -> Value {
    let si = !e.is_null();
    let g = match a.0.split('/').next() { Some("story") => "Avance de Minecraft · Historia", Some("nether") => "Avance de Minecraft · Nether", Some("end") => "Avance de Minecraft · El End", Some("adventure") => "Avance de Minecraft · Aventura", _ => "Avance de Minecraft · Granja" };
    let tapado = a.3 && !si;
    json!({"id": format!("mc:{}", a.0), "cat": "mc", "tier": a.1.to_string(), "name": if tapado { "Logro secreto" } else { a.2 }, "desc": if tapado { "Sigue jugando para descubrirlo" } else { g }, "secret": a.3, "got": si, "t": e["t"].as_u64().unwrap_or(0),
        "seen": e["seen"] != false, "have": u8::from(si), "goal": 1, "pct": if si { 100 } else { 0 }, "pts": puntos(a.1), "bonus": true})
}
/// «2024-01-02 10:20:30 +0100» → milisegundos.
fn hora_avance(t: &str) -> Option<u64> {
    let n = |a: usize, b: usize| t.get(a..b).and_then(|x| x.parse::<i64>().ok());
    let s = sistema::dia(n(0, 4)?, n(5, 7)?, n(8, 10)?) * 86_400 + n(11, 13)? * 3600 + n(14, 16)? * 60 + n(17, 19)?;
    let z = (n(21, 23)? * 60 + n(23, 25)?) * 60;
    u64::try_from((if t.get(20..21)? == "-" { s + z } else { s - z }) * 1000).ok()
}
fn hechos(j: &Value, desde: u64) -> Vec<String> {
    j.as_object().into_iter().flatten().filter(|(_, v)| v["done"] == true).filter_map(|(k, v)| {
        let k = k.strip_prefix("minecraft:").filter(|k| AVANCES.iter().any(|a| a.0 == *k))?;
        let t = v["criteria"].as_object()?.values().filter_map(|x| hora_avance(x.as_str()?)).max()?;
        (t >= desde).then(|| k.to_string())
    }).collect()
}

/// Qué contador sube cada acción que termina bien.
fn cuenta(canal: &str, a: &Value, r: &Value) -> Vec<(&'static str, u64)> {
    let si = |k: &'static str| vec![(k, 1)];
    let hecho = r["canceled"] != true && !r.is_null() && *r != false;
    match canal {
        "mod:install" | "drop:install" => si("modsInstalled"),
        "mods:add" => vec![("modsInstalled", r.as_u64().unwrap_or(0))],
        "mods:bundle" => vec![("modsInstalled", a["slugs"].as_array().map_or(1, |l| l.len().max(1)) as u64)],
        "pack" => si("packsInstalled"),
        "pack:install" => if a["text"].is_string() { vec![("packsInstalled", 1), ("packLinks", 1)] } else { si("packsInstalled") },
        "share:make" => si("packShares"),
        "inst:export" | "settings:export" if hecho => si("exports"),
        "inst:import" | "settings:import" if hecho => si("imports"),
        "bk:create" if hecho => si("backups"),
        "worlds:backup" => si("backups"),
        "clean:run" => si("cleans"),
        "diag:run" => si("diags"),
        "skin:save" if hecho => si("skinsSaved"),
        "nmenu:addbg" if r["added"].as_array().is_some_and(|l| !l.is_empty()) => si("bgAdded"),
        "inst:optimize" => si("optimized"),
        "bench:run" => si("bench"),
        "bench:apply" => si("benchApply"),
        _ => vec![],
    }
}

impl Core {
    fn con_logros<R>(&self, f: impl FnOnce(&mut Value) -> R) -> R {
        let mut g = candado(&self.logros.estado);
        let f_ = self.pdir.join("logros.json");
        let st = g.get_or_insert_with(|| {
            let s = datos::leer_json(&f_).unwrap_or(Value::Null);
            let mut s = if s["rst"] == 3 { s } else { json!({"rst": 3, "ver": s["ver"], "lang": s["lang"]}) };
            for k in ["unlocked", "counters"] {
                if !s[k].is_object() {
                    s[k] = json!({});
                }
            }
            if !s["mcSince"].is_u64() {
                s["mcSince"] = json!(datos::ahora_ms());
            }
            s
        });
        let antes = st.clone();
        let r = f(st);
        if *st != antes || !f_.exists() {
            let _ = datos::guardar_json(&f_, st);
        }
        r
    }
    /// Avances conseguidos en mundos de un jugador de instancias con el menú de Nova.
    fn avances(&self, desde: u64) -> HashSet<String> {
        let mut mem = candado(&self.logros.avances);
        let mut o = HashSet::new();
        for i in self.instancias().iter().filter(|i| nova_vale(i)) {
            let sv = self.dir_ins(i["id"].as_str().unwrap_or("")).join("saves");
            for w in datos::carpetas(&sv) {
                let d = sv.join(w).join("advancements");
                for f in datos::nombres(&d).into_iter().filter(|f| f.ends_with(".json")) {
                    let p = d.join(f);
                    let m = datos::mtime_ms(&p);
                    if m < desde {
                        continue;
                    }
                    if mem.get(&p).is_none_or(|e| e.0 != m) {
                        let j = std::fs::read(&p).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null);
                        mem.insert(p.clone(), (m, hechos(&j, desde)));
                    }
                    o.extend(mem[&p].1.iter().cloned());
                }
            }
        }
        o
    }
    fn medir(&self) -> (Value, Map<String, Value>) {
        let cap = self.cuantas_capturas() as u64;
        let st = self.con_logros(|s| {
            // las capturas que ya había antes no cuentan
            if !s["shotsBase"].is_u64() {
                s["shotsBase"] = json!(cap);
            }
            s.clone()
        });
        let mut m = metricas(&self.partidas(), self.instancias().iter().filter(|i| i["hidden"] != true).count(), cap.saturating_sub(st["shotsBase"].as_u64().unwrap_or(0)), &st["counters"]);
        m.insert("unlockedCount".into(), json!(LOGROS.iter().filter(|d| !st["unlocked"][d.id].is_null()).count()));
        (st, m)
    }
    /// Mira si hay logros nuevos y avisa.
    pub fn revisar_logros(&self) {
        let Some(_t) = self.turno("logros") else { return };
        let (st, m) = self.medir();
        let ya = &st["unlocked"];
        let av = self.avances(st["mcSince"].as_u64().unwrap_or(0));
        let mut l: Vec<String> = AVANCES.iter().map(|a| format!("mc:{}", a.0)).filter(|k| ya[k].is_null() && av.contains(&k[3..])).collect();
        l.extend(nuevos(&m, ya).into_iter().map(String::from));
        if l.is_empty() {
            return;
        }
        let e = json!({"t": datos::ahora_ms(), "seen": false});
        self.con_logros(|s| l.iter().for_each(|k| s["unlocked"][k] = e.clone()));
        for k in &l {
            let v = match k.strip_prefix("mc:") {
                Some(a) => AVANCES.iter().find(|x| x.0 == a).map(|a| vista_avance(a, &e)),
                None => LOGROS.iter().chain([&PLATINO]).find(|d| d.id == k).map(|d| vista(d, &m, &e)),
            }.unwrap_or(Value::Null);
            let t = |k: &str| self.host.traducir(v[k].as_str().unwrap_or(""));
            self.aviso_juego(if k == PLATINO.id { "platino" } else { "logro" }, &format!("{} · {}", t("name"), t("desc")));
            self.host.emitir("logro:unlock", v);
        }
        if self.alguna_abierta() {
            self.escribir_logros();
        }
    }
    pub fn logro(self: &Arc<Self>, clave: &str, n: u64) {
        if n > 0 {
            self.con_logros(|s| s["counters"][clave] = json!(s["counters"][clave].as_u64().unwrap_or(0) + n));
            self.revisar_pronto();
        }
    }
    pub fn revisar_pronto(self: &Arc<Self>) {
        let c = self.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(500));
            c.revisar_logros();
        });
    }
    /// Se llama con cada acción de la interfaz que termina bien.
    pub(crate) fn apuntar_accion(self: &Arc<Self>, canal: &str, a: &Value, r: &Value) {
        for (k, n) in cuenta(canal, a, r) {
            self.logro(k, n);
        }
        if canal == "cfg:set" {
            let n = a.as_object().into_iter().flatten().filter(|(k, _)| !["setupDone", "myServers", "last", "_", "win", "seenVersion"].iter().any(|p| k.starts_with(p))).count();
            self.logro("settings", n as u64);
            if let Some(l) = a["lang"].as_str().filter(|l| !l.is_empty()) {
                if self.con_logros(|s| std::mem::replace(&mut s["lang"], json!(l))).as_str().is_some_and(|x| !x.is_empty() && x != l) {
                    self.logro("langs", 1);
                }
            }
            if a["streamer"] == true {
                self.logro("streamerOn", 1);
            }
        }
    }
    /// Al abrir: si la versión cambió desde la última vez, es una actualización.
    pub fn logros_al_abrir(self: &Arc<Self>) {
        let v = env!("CARGO_PKG_VERSION");
        let antes = self.con_logros(|s| std::mem::replace(&mut s["ver"], json!(v)));
        if antes.as_str().is_some_and(|x| x != v) {
            self.logro("updates", 1);
        }
        self.revisar_pronto();
    }
    pub fn ver_logros(&self) -> Value {
        let (st, m) = self.medir();
        let u = &st["unlocked"];
        let l: Vec<Value> = LOGROS.iter().chain([&PLATINO]).map(|d| vista(d, &m, &u[d.id])).collect();
        let a: Vec<Value> = AVANCES.iter().map(|a| vista_avance(a, &u[format!("mc:{}", a.0)])).collect();
        let si = |l: &[Value]| l.iter().filter(|x| x["got"] == true).count();
        let pts = |todos: bool| l.iter().filter(|x| todos || x["got"] == true).filter_map(|x| x["pts"].as_u64()).sum::<u64>();
        json!({"got": si(&l), "total": l.len(), "pts": pts(false), "ptsTotal": pts(true), "plat": !u[PLATINO.id].is_null(), "mcGot": si(&a), "mcTotal": a.len(), "list": l.iter().chain(&a).collect::<Vec<_>>()})
    }
    pub fn logros_vistos(&self) {
        self.con_logros(|s| for e in s["unlocked"].as_object_mut().into_iter().flatten().map(|x| x.1).filter(|e| e["seen"] == false) {
            e["seen"] = json!(true);
        });
    }
    /// Lo que lee la pantalla «Logros» del juego, ya traducido y con los secretos tapados.
    pub fn escribir_logros(&self) {
        let (st, m) = self.medir();
        let t = |s: &str| self.host.traducir(s);
        let hacer = |d: &Logro| {
            let e = &st["unlocked"][d.id];
            let v = vista(d, &m, e);
            let tapado = d.secreto && e.is_null();
            json!({"id": d.id, "cat": d.cat, "tier": d.tipo.to_string(), "n": if tapado { "???".into() } else { t(d.nombre) }, "d": t(v["desc"].as_str().unwrap_or("")), "i": if tapado { "lock" } else { CATEGORIAS.iter().find(|c| c.0 == d.cat).map_or("trophy", |c| c.2) },
                "got": v["got"], "t": v["t"], "have": v["have"].as_f64().unwrap_or(0.0) as u64, "goal": d.meta, "pct": v["pct"], "sec": tapado})
        };
        let l: Vec<Value> = LOGROS.iter().map(hacer).collect();
        let o = json!({"v": 1, "t": datos::ahora_ms(), "lang": self.host.idioma(), "got": l.iter().filter(|x| x["got"] == true).count(), "total": l.len(), "cats": CATEGORIAS.map(|c| json!({"id": c.0, "n": t(c.1)})),
            "tiers": TIPOS.iter().map(|x| (x.0.to_string(), json!(t(x.1)))).collect::<Map<_, _>>(), "plat": hacer(&PLATINO), "list": l});
        let f = self.dir_nova().join("logros.json");
        let tmp = datos::con_sufijo(&f, ".tmp");
        let _ = std::fs::write(&tmp, o.to_string()).map(|()| datos::mover(&tmp, &f));
    }

    // ---- pestaña Perfil ----
    pub fn ver_perfil(&self) -> Value {
        let cfg = self.cfg();
        let a = crate::cuentas::estado(&cfg).1;
        let id = a["id"].as_str().unwrap_or("");
        let d = self.partidas();
        let mias: Vec<&Value> = d["sessions"].as_array().into_iter().flatten().filter(|s| s["acc"].as_str().is_none_or(|x| x.is_empty() || x == id)).collect();
        let mas = |k: &str| {
            let mut m: Vec<(&str, u64)> = vec![];
            for s in &mias {
                let (Some(n), t) = (s[k].as_str().filter(|n| !n.is_empty()), s["ms"].as_u64().unwrap_or(0)) else { continue };
                match m.iter_mut().find(|x| x.0 == n) {
                    Some(x) => x.1 += t,
                    None => m.push((n, t)),
                }
            }
            m.into_iter().reduce(|a, b| if b.1 > a.1 { b } else { a }).map_or(Value::Null, |x| json!({"name": x.0, "ms": x.1}))
        };
        let v = self.ver_logros();
        let l: Vec<&Value> = v["list"].as_array().into_iter().flatten().filter(|x| x["bonus"] != true && x["tier"] != "p").collect();
        let fav: Vec<&&Value> = cfg["logroFavs"][id].as_array().into_iter().flatten().filter_map(|f| l.iter().find(|x| x["id"] == *f && x["got"] == true)).take(3).collect();
        json!({"id": id, "name": a["name"], "type": a["type"], "ms": mias.iter().filter_map(|s| s["ms"].as_u64()).sum::<u64>(), "sessions": mias.len(), "inst": mas("name"), "ver": mas("mc"),
            "got": l.iter().filter(|x| x["got"] == true).count(), "total": l.len(), "plat": v["plat"], "favs": fav, "list": l, "skin": self.skin_elegida(id).or_else(|| Some(self.skin_guardada(a["name"].as_str().unwrap_or(""))).filter(|p| a["type"] == "microsoft" && p.is_file())).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(),
            "model": self.ver_skins()["skins"].as_array().into_iter().flatten().find(|x| x["id"] == cfg["skinSel"][id]).map_or(json!("classic"), |x| x["model"].clone())})
    }
    pub fn logros_favoritos(&self, l: &Value) -> crate::error::Result<()> {
        let ya = self.con_logros(|s| s["unlocked"].clone());
        let mut o: Vec<&Value> = vec![];
        for x in l.as_array().into_iter().flatten().filter(|x| x.as_str().is_some_and(|k| !ya[k].is_null() && LOGROS.iter().any(|d| d.id == k))) {
            if !o.contains(&x) && o.len() < 3 {
                o.push(x);
            }
        }
        self.cambiar_cfg(|c| {
            let id = crate::cuentas::estado(c).1["id"].as_str().unwrap_or("").to_string();
            if !c["logroFavs"].is_object() {
                c["logroFavs"] = json!({});
            }
            c["logroFavs"][id] = json!(o);
            Ok(())
        })?;
        Ok(())
    }
}
/// Instancias en las que se puede jugar con el menú de Nova.
pub fn nova_vale(i: &Value) -> bool {
    i["noNova"] != true && matches!(i["ld"].as_str().unwrap_or("Vanilla"), "Vanilla" | "Fabric" | "") && nova::VERSIONES.iter().any(|v| i["mc"] == *v)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pruebas::core;
    #[test]
    fn metricas_y_platino() {
        let h = 3_600_000u64;
        let s = |dias: u64, mc: &str, ld: &str, sv: &str, ms: u64| json!({"start": 1_700_000_000_000u64 + dias * 24 * h, "ms": ms, "mc": mc, "ld": ld, "server": sv});
        let d = json!({"sessions": [s(0, "1.8.9", "Vanilla", "", 2 * h), s(1, "26.1", "Fabric", "Hypixel", h), s(2, "1.21", "Fabric", "hypixel", h), s(9, "1.21", "Forge", "", 0)], "before": [{"ms": h}]});
        let m = metricas(&d, 3, 1, &json!({"clips": 2}));
        for (k, v) in [("launches", 4.0), ("hours", 5.0), ("longest", 2.0), ("streak", 3.0), ("days", 4.0), ("loaders", 3.0), ("versions", 3.0), ("oldMc", 1.0), ("newMc", 1.0), ("serversDistinct", 1.0), ("serverSessions", 2.0), ("serverHours", 2.0), ("clips", 2.0)] {
            assert_eq!(tengo(&m, k), v, "{k}");
        }
        let n = nuevos(&m, &json!({"j1": 1}));
        assert!(n.contains(&"i3") && n.contains(&"cl1") && !n.contains(&"j1") && !n.contains(&"plat"));
        let mut todos: Map<String, Value> = LOGROS.iter().map(|d| (d.id.to_string(), json!(1))).collect();
        assert_eq!(nuevos(&Map::new(), &Value::Object(todos.clone())), ["plat"]);
        todos.remove("cn1");
        assert!(nuevos(&Map::new(), &Value::Object(todos)).is_empty());
        assert_eq!(LOGROS.iter().map(|d| d.id).collect::<HashSet<_>>().len(), LOGROS.len());
    }
    #[test]
    fn avances_de_minecraft() {
        let t = hora_avance("2024-01-02 10:20:30 +0100").unwrap();
        assert_eq!(t, 1_704_187_230_000);
        let j = json!({"minecraft:story/mine_stone": {"done": true, "criteria": {"a": "2024-01-02 10:20:30 +0100"}}, "minecraft:story/smelt_iron": {"done": false, "criteria": {"a": "2024-01-02 10:20:30 +0100"}}, "minecraft:recipes/x": {"done": true, "criteria": {}}, "DataVersion": 1});
        assert_eq!(hechos(&j, t), ["story/mine_stone"]);
        assert!(hechos(&j, t + 1).is_empty());
    }
    #[test]
    fn contar_avisar_y_perfil() {
        let (_d, c) = core();
        c.con_logros(|s| s["counters"]["backups"] = json!(1));
        c.revisar_logros();
        let v = c.ver_logros();
        let b = v["list"].as_array().unwrap().iter().find(|x| x["id"] == "bk1").unwrap();
        assert_eq!((&b["got"], &b["seen"], &v["got"]), (&json!(true), &json!(false), &json!(1)));
        c.logros_vistos();
        c.logros_favoritos(&json!(["bk1", "bk1", "j500", "x"])).unwrap();
        let p = c.ver_perfil();
        assert_eq!((p["favs"].as_array().unwrap().len(), &p["got"]), (1, &json!(1)));
        c.escribir_logros();
        let g = datos::leer_json(&c.dir_nova().join("logros.json")).unwrap();
        assert_eq!((g["list"].as_array().unwrap().len(), &g["got"]), (LOGROS.len(), &json!(1)));
        assert!(g["list"].as_array().unwrap().iter().any(|x| x["n"] == "???"));
    }
}
