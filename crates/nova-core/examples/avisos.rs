//! Genera AVISOS-DE-TERCEROS.txt con las licencias de las bibliotecas que van dentro del programa.
//! Uso, desde la raíz del repositorio y después de compilar: `cargo run -p nova-core --example avisos`
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let raiz = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let sal = std::process::Command::new(env!("CARGO")).current_dir(&raiz).args(["metadata", "--format-version", "1", "--locked", "--offline", "--filter-platform", "x86_64-pc-windows-msvc"]).output()?;
    if !sal.status.success() {
        return Err(String::from_utf8_lossy(&sal.stderr).into());
    }
    let meta: Value = serde_json::from_slice(&sal.stdout)?;
    let s = |v: &Value| v.as_str().unwrap_or("").to_string();
    let l = |v: &Value| v.as_array().cloned().unwrap_or_default();
    let nodos: HashMap<String, Value> = l(&meta["resolve"]["nodes"]).into_iter().map(|n| (s(&n["id"]), n)).collect();
    let propios: Vec<String> = l(&meta["workspace_members"]).iter().map(s).collect();

    // solo lo que acaba en el .exe: se siguen las dependencias normales, no las de compilar ni las de pruebas
    let (mut van, mut cola) = (HashSet::new(), propios.clone());
    while let Some(i) = cola.pop() {
        if van.insert(i.clone()) {
            cola.extend(l(&nodos[&i]["deps"]).iter().filter(|d| l(&d["dep_kinds"]).iter().any(|k| k["kind"].is_null())).map(|d| s(&d["pkg"])));
        }
    }
    let mut terceros: Vec<Value> = l(&meta["packages"]).into_iter().filter(|p| van.contains(&s(&p["id"])) && !propios.contains(&s(&p["id"]))).collect();
    terceros.sort_by_key(|p| (s(&p["name"]), s(&p["version"])));

    let mut textos: BTreeMap<String, (String, BTreeSet<String>)> = BTreeMap::new();
    let mut sin_texto = vec![];
    let mut o = String::from("AVISOS DE LICENCIAS DE TERCEROS - Nova Launcher Rust\n\nEl programa incluye las siguientes bibliotecas, cada una con su propia licencia.\nMinecraft, Java (Eclipse Temurin), los cargadores y los mods no se incluyen: se descargan de sus servidores al usarlos.\n\n");
    for p in &terceros {
        let (nombre, lic) = (format!("{} {}", s(&p["name"]), s(&p["version"])), p["license"].as_str().unwrap_or("ver su texto"));
        o += format!("{nombre}  -  {lic}  -  {}", s(&p["repository"])).trim_end_matches([' ', '-']);
        o.push('\n');
        let ruta = s(&p["manifest_path"]);
        let mut hay = false;
        for f in std::fs::read_dir(Path::new(&ruta).parent().ok_or("sin carpeta")?)?.flatten() {
            let n = f.file_name().to_string_lossy().to_lowercase();
            if !f.path().is_file() || !["license", "licence", "unlicense", "unlicence", "copying", "notice", "copyright"].iter().any(|x| n.starts_with(x)) {
                continue;
            }
            hay = true;
            let t = String::from_utf8_lossy(&std::fs::read(f.path())?).replace("\r\n", "\n").trim().to_string();
            // el mismo texto con otros espacios cuenta como el mismo
            textos.entry(t.split_whitespace().collect::<Vec<_>>().join(" ")).or_insert_with(|| (t, BTreeSet::new())).1.insert(nombre.clone());
        }
        if !hay {
            sin_texto.push(format!("{nombre} ({lic})"));
        }
    }
    let mut t: Vec<_> = textos.into_values().collect();
    t.sort_by_key(|x| (std::cmp::Reverse(x.1.len()), x.1.first().cloned()));
    let raya = "=".repeat(72);
    for (texto, de) in &t {
        o += &format!("\n{raya}\nSe aplica a: {}\n{raya}\n{texto}\n", de.iter().cloned().collect::<Vec<_>>().join(", "));
    }
    std::fs::write(raiz.join("AVISOS-DE-TERCEROS.txt"), o)?;
    println!("{} bibliotecas, {} textos; sin archivo de licencia: {}", terceros.len(), t.len(), sin_texto.join(", "));
    println!("{:?}", terceros.iter().map(|p| s(&p["license"])).collect::<BTreeSet<_>>());
    Ok(())
}
