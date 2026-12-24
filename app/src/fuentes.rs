//! Tipografías: las que ya trae Windows, leídas directamente de su carpeta.
use crate::anfitrion::mapear;
use egui::{FontData, FontDefinitions, FontFamily};
use std::path::PathBuf;
use std::sync::Arc;

/// Nombre, archivo normal y archivo en negrita (con su número dentro de los `.ttc`).
const LISTA: [(&str, &str, &str); 26] = [
    ("Segoe UI", "segoeui.ttf", "segoeuib.ttf"),
    ("Segoe UI Variable", "SegUIVar.ttf", "segoeuib.ttf"),
    ("Bahnschrift", "bahnschrift.ttf", "bahnschrift.ttf"),
    ("Calibri", "calibri.ttf", "calibrib.ttf"),
    ("Arial", "arial.ttf", "arialbd.ttf"),
    ("Tahoma", "tahoma.ttf", "tahomabd.ttf"),
    ("Verdana", "verdana.ttf", "verdanab.ttf"),
    ("Trebuchet MS", "trebuc.ttf", "trebucbd.ttf"),
    ("Century Gothic", "GOTHIC.TTF", "GOTHICB.TTF"),
    ("Candara", "Candara.ttf", "Candarab.ttf"),
    ("Corbel", "corbel.ttf", "corbelb.ttf"),
    ("Franklin Gothic Medium", "framd.ttf", "framd.ttf"),
    ("Ebrima", "ebrima.ttf", "ebrimabd.ttf"),
    ("Gill Sans MT", "GIL_____.TTF", "GILB____.TTF"),
    ("Cambria", "cambria.ttc", "cambriab.ttf"),
    ("Constantia", "constan.ttf", "constanb.ttf"),
    ("Georgia", "georgia.ttf", "georgiab.ttf"),
    ("Palatino Linotype", "pala.ttf", "palab.ttf"),
    ("Sitka Text", "SitkaVF.ttf", "SitkaVF.ttf"),
    ("Times New Roman", "times.ttf", "timesbd.ttf"),
    ("Comic Sans MS", "comic.ttf", "comicbd.ttf"),
    ("Impact", "impact.ttf", "impact.ttf"),
    ("Consolas", "consola.ttf", "consolab.ttf"),
    ("Cascadia Code", "CascadiaCode.ttf", "CascadiaCode.ttf"),
    ("Lucida Console", "lucon.ttf", "lucon.ttf"),
    ("Courier New", "cour.ttf", "courbd.ttf"),
];
fn ruta(f: &str) -> PathBuf {
    PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into())).join("Fonts").join(f)
}
pub fn disponibles() -> Vec<&'static str> {
    LISTA.iter().filter(|x| ruta(x.1).exists()).map(|x| x.0).collect()
}

pub fn poner(ctx: &egui::Context, nombre: &str, negrita: bool, dislexia: bool) {
    let nombre = if dislexia { "Verdana" } else { nombre };
    let x = LISTA.iter().find(|x| x.0 == nombre && ruta(x.1).exists()).unwrap_or(&LISTA[0]);
    let mut d = FontDefinitions::empty();
    let mut cargar = |k: &str, f: &str| {
        let Some(b) = mapear(&ruta(f)) else { return false };
        d.font_data.insert(k.into(), Arc::new(FontData::from_static(b)));
        true
    };
    let hay: Vec<&str> = [("n", x.1), ("b", x.2), ("m", "consola.ttf"), ("s", "seguisym.ttf"), ("u", "segoeui.ttf")].into_iter().filter(|(k, f)| cargar(k, f)).map(|x| x.0).collect();
    let l = |v: &[&str]| -> Vec<String> { v.iter().filter(|k| hay.contains(k)).map(|k| k.to_string()).collect() };
    d.families.insert(FontFamily::Proportional, if negrita { l(&["b", "n", "u", "s"]) } else { l(&["n", "u", "s"]) });
    d.families.insert(FontFamily::Name("negrita".into()), l(&["b", "n", "u", "s"]));
    d.families.insert(FontFamily::Monospace, l(&["m", "u", "s"]));
    ctx.set_fonts(d);
}
