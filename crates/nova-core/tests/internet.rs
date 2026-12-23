//! Pruebas contra los servidores de verdad (Mojang, Fabric, Forge, NeoForge y Modrinth). Necesitan internet, por eso no van con las normales:
//! `cargo test --test internet -- --ignored`
use nova_core::{ipc::atender, Core, Host};
use serde_json::{json, Value};
use std::sync::Arc;

struct Mudo;
impl Host for Mudo {
    fn emitir(&self, _: &str, _: Value) {}
}
fn core() -> (tempfile::TempDir, Arc<Core>) {
    let d = tempfile::tempdir().unwrap();
    let c = Core::abrir(d.path().join("datos"), &[], Arc::new(Mudo)).unwrap();
    (d, c)
}
const API: &str = "https://api.modrinth.com/v2";

#[test]
#[ignore = "necesita internet"]
fn listas_de_versiones() {
    let (_d, c) = core();
    let v = atender(&c, "versions", &Value::Null).unwrap();
    assert!(v["v"].as_array().unwrap().iter().any(|x| x["id"] == "1.21.1" && x["type"] == "release"));
    for (ld, mc) in [("Fabric", "1.21.1"), ("Forge", "1.20.1"), ("NeoForge", "1.21.1")] {
        let l = atender(&c, "loader:versions", &json!({"ld": ld, "mc": mc})).unwrap();
        assert!(!l.as_array().unwrap().is_empty(), "{ld}");
    }
    assert_eq!(atender(&c, "loader:versions", &json!({"ld": "NeoForge", "mc": "1.8.9"})).unwrap(), json!([]));
    assert!(atender(&c, "http", &json!({"url": "https://launchercontent.mojang.com/v2/javaPatchNotes.json"})).unwrap()["entries"].is_array());
}

#[test]
#[ignore = "necesita internet"]
fn ciclo_de_un_mod() {
    let (_d, c) = core();
    let pide = |k: &str, a: Value| atender(&c, k, &a).unwrap_or_else(|e| panic!("{k}: {e}"));
    let i = pide("inst:save", json!({"name": "P", "mc": "1.21.1", "ld": "Fabric"}));
    let id = i["id"].as_str().unwrap();
    assert!(c.jars(id).iter().any(|f| f.starts_with("fabric-api")), "Fabric API se pone sola");
    assert!(pide("mods:search", json!({"url": format!("{API}/search?query=sodium&limit=5")}))["hits"][0]["title"].is_string());

    // una versión antigua a propósito, para tener algo que actualizar
    let vs = pide("http", json!({"url": format!("{API}/project/sodium/version?game_versions=%5B%221.21.1%22%5D&loaders=%5B%22fabric%22%5D")}));
    let v = vs.as_array().unwrap().last().unwrap();
    let f = &v["files"][0];
    pide("mod:install", json!({"url": f["url"], "name": f["filename"], "inst": id, "dir": "mods", "sha1": f["hashes"]["sha1"], "sha512": f["hashes"]["sha512"]}));
    let l = pide("mods:list", json!(id));
    let hs: Vec<&Value> = l.as_array().unwrap().iter().map(|m| &m["sha1"]).collect();
    let r = pide("mods:check", json!({"id": id, "hashes": hs}));
    let s = &r[f["hashes"]["sha1"].as_str().unwrap()];
    assert_eq!(s["title"], "Sodium");
    let up = &s["update"];
    assert!(up["url"].is_string(), "{s}");
    pide("mods:update", json!({"id": id, "file": f["filename"], "url": up["url"], "filename": up["filename"], "sha1": up["sha1"], "sha512": up["sha512"]}));
    assert_eq!(c.jars(id).iter().filter(|x| x.contains("sodium")).count(), 1, "la vieja se quita");
    assert_eq!(pide("mods:projects", json!({"id": id, "dir": "mods"}))["ids"].as_array().unwrap().len(), 2);

    // una huella que no coincide no instala nada
    let e = atender(&c, "mod:install", &json!({"url": f["url"], "name": "malo.jar", "inst": id, "sha1": "0".repeat(40)})).unwrap_err();
    assert!(e.msg.contains("huella") && e.msg.contains("‹informe: "), "{e}");
    assert!(!c.dir_ins(id).join("mods/malo.jar").exists());

    // revisión: un mod sin su dependencia obligatoria
    let r = pide("mods:bundle", json!({"id": id, "slugs": ["modmenu", "esto-no-existe-nova"]}));
    assert_eq!(r["failed"], json!(["esto-no-existe-nova"]));
    for x in c.jars(id).iter().filter(|x| x.contains("placeholder") || x.contains("fabric-api")) {
        pide("mods:remove", json!({"id": id, "file": x}));
    }
    let r = pide("mods:precheck", json!({"id": id}));
    assert!(!r["missing"].as_array().unwrap().is_empty(), "{r}");
    assert!(r["problems"].as_array().unwrap().is_empty(), "{r}");
}

#[test]
#[ignore = "necesita internet"]
fn optimizar_y_exportar() {
    let (d, c) = core();
    let i = c.nueva_instancia(&json!({"name": "O", "mc": "1.21.1", "ld": "Fabric"})).unwrap();
    let id = i["id"].as_str().unwrap();
    std::fs::write(c.dir_ins(id).join("options.txt"), "renderDistance:32\n").unwrap();
    let r = atender(&c, "inst:optimize", &json!(id)).unwrap();
    assert!(r["failed"].as_array().unwrap().is_empty() && r["changes"][0]["to"] == "12", "{r}");
    assert!(c.dir_ins(id).join("options.nova-antes.txt").exists());
    // exportar como modpack: los mods conocidos van como enlace, y al importarlo se vuelven a descargar
    let f = d.path().join("o.mrpack");
    let r = c.exportar_mrpack(&i, &f, false).unwrap();
    assert!(r["linked"].as_u64().unwrap() >= 5 && r["own"] == 0, "{r}");
    let n = c.importar_archivo(&f).unwrap();
    assert_eq!(n["failed"], json!([]));
    assert_eq!(c.jars(n["ins"]["id"].as_str().unwrap()), c.jars(id));
}

#[test]
#[ignore = "necesita internet"]
fn modpack_de_modrinth() {
    let (_d, c) = core();
    // Fabulously Optimized, última versión para 1.21.1
    let v = atender(&c, "pack:versions", &json!("1KVo5zza")).unwrap();
    let v = v.as_array().unwrap().iter().find(|v| v["mc"].as_array().unwrap().contains(&json!("1.21.1"))).unwrap();
    let r = atender(&c, "pack", &json!({"id": "1KVo5zza", "vid": v["id"]})).unwrap();
    assert_eq!((&r["failed"], &r["ins"]["ld"], &r["ins"]["mc"]), (&json!([]), &json!("Fabric"), &json!("1.21.1")));
    assert!(c.jars(r["ins"]["id"].as_str().unwrap()).len() > 20);
}

#[test]
#[ignore = "necesita internet"]
fn imagen_en_cache() {
    let (_d, c) = core();
    let p = atender(&c, "http", &json!({"url": format!("{API}/project/sodium")})).unwrap();
    let (t, b) = c.imagen(p["icon_url"].as_str().unwrap()).unwrap();
    assert!(t.starts_with("image/") && !b.is_empty());
    assert_eq!(c.imagen(p["icon_url"].as_str().unwrap()).unwrap().1, b);
}
