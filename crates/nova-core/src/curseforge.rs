//! CurseForge con la clave de API de cada persona. Las respuestas se devuelven con la misma forma que las de Modrinth: la interfaz no distingue.
use crate::error::{Error, Result};
use crate::{bail, red, Core};
use serde_json::{json, Value};

const API: &str = "https://api.curseforge.com/v1/mods";
const CARGADORES: [(&str, u32); 3] = [("Forge", 1), ("Fabric", 4), ("NeoForge", 6)];

fn busqueda(v: &Value) -> Value {
    let l: Vec<Value> = v["data"].as_array().into_iter().flatten().map(|h| json!({
        "project_id": h["id"].to_string(), "slug": h["slug"], "title": h["name"], "description": h["summary"], "icon_url": h["logo"]["thumbnailUrl"], "author": h["authors"][0]["name"],
        "downloads": h["downloadCount"].as_f64().unwrap_or(0.0) as u64, "follows": h["thumbsUpCount"].as_u64().unwrap_or(0), "categories": [], "versions": [], "link": h["links"]["websiteUrl"], "cf": true})).collect();
    json!({"total_hits": v["pagination"]["totalCount"].as_u64().unwrap_or(l.len() as u64), "hits": l})
}
fn archivos(v: &Value) -> Value {
    v["data"].as_array().into_iter().flatten().filter(|f| f["downloadUrl"].as_str().is_some_and(|u| red::descarga_permitida(u).is_ok())).map(|f| {
        let g: Vec<&str> = f["gameVersions"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let sha1 = f["hashes"].as_array().into_iter().flatten().find(|h| h["algo"] == 1).map_or(Value::Null, |h| h["value"].clone());
        json!({"id": f["id"].to_string(), "project_id": f["modId"].to_string(), "name": f["displayName"], "version_number": f["fileName"], "game_versions": g.iter().filter(|x| x.starts_with(|c: char| c.is_ascii_digit())).collect::<Vec<_>>(),
            "loaders": g.iter().map(|x| x.to_lowercase()).filter(|x| ["fabric", "forge", "neoforge"].contains(&x.as_str())).collect::<Vec<_>>(), "version_type": match f["releaseType"].as_u64() { Some(2) => "beta", Some(3) => "alpha", _ => "release" },
            "date_published": f["fileDate"], "dependencies": [], "files": [{"url": f["downloadUrl"], "filename": f["fileName"], "primary": true, "size": f["fileLength"], "hashes": {"sha1": sha1}}]})
    }).collect()
}

impl Core {
    fn curseforge(&self, u: &str) -> Result<Value> {
        let c = self.cfg();
        let k = c["cfKey"].as_str().map(str::trim).filter(|k| !k.is_empty() && k.is_ascii()).ok_or_else(|| Error::new("Pon tu clave de CurseForge en Ajustes → Cuenta, o usa Modrinth (no necesita clave)."))?.to_string();
        match red::leer(self.red.http.get(u).header("x-api-key", k).send()?) {
            Err(e) if e.http == Some(403) => bail!("CurseForge no acepta la clave: revísala en Ajustes → Cuenta"),
            r => r,
        }
    }
    pub fn buscar_curseforge(&self, a: &Value) -> Result<Value> {
        let t = |k: &str| a[k].as_str().unwrap_or("");
        let clase = match t("kind") { "modpack" => 4471, "shader" => 6552, "resourcepack" => 12, _ => 6 };
        let orden = match t("sort") { "downloads" => 6, "newest" => 11, "updated" => 3, _ => 2 };
        let mut u = format!("{API}/search?gameId=432&classId={clase}&pageSize=30&index={}&sortField={orden}&sortOrder=desc&searchFilter={}", a["off"].as_u64().unwrap_or(0), red::cod(t("q")));
        if !t("mc").is_empty() {
            u += &format!("&gameVersion={}", red::cod(t("mc")));
        }
        if let Some(l) = CARGADORES.iter().find(|l| clase == 6 && l.0 == t("ld")) {
            u += &format!("&modLoaderType={}", l.1);
        }
        Ok(busqueda(&self.curseforge(&u)?))
    }
    pub fn archivos_curseforge(&self, a: &Value) -> Result<Value> {
        let id: u64 = a["id"].as_str().unwrap_or("").parse().map_err(|_| Error::new("Proyecto no válido"))?;
        Ok(archivos(&self.curseforge(&format!("{API}/{id}/files?pageSize=50"))?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn misma_forma_que_modrinth() {
        let b = busqueda(&json!({"data": [{"id": 5, "name": "JEI", "summary": "x", "logo": {"thumbnailUrl": "u"}, "authors": [{"name": "mezz"}], "downloadCount": 7.0}], "pagination": {"totalCount": 90}}));
        assert_eq!((&b["total_hits"], &b["hits"][0]["project_id"], &b["hits"][0]["downloads"]), (&json!(90), &json!("5"), &json!(7)));
        let f = |u: &str| json!({"id": 1, "modId": 5, "fileName": "j.jar", "gameVersions": ["1.21.1", "NeoForge", "Client"], "downloadUrl": u, "hashes": [{"algo": 2, "value": "m"}, {"algo": 1, "value": "s"}]});
        let a = archivos(&json!({"data": [f("https://edge.forgecdn.net/j.jar"), f("https://malo.net/j.jar"), {"id": 2}]}));
        assert_eq!(a.as_array().unwrap().len(), 1);
        assert_eq!((&a[0]["loaders"], &a[0]["game_versions"], &a[0]["files"][0]["hashes"]["sha1"]), (&json!(["neoforge"]), &json!(["1.21.1"]), &json!("s")));
        assert!(crate::pruebas::core().1.buscar_curseforge(&json!({})).unwrap_err().msg.contains("clave"));
    }
}
