//! Explica en español por qué se cerró Minecraft a partir de sus últimas líneas.
use regex::Regex;
use serde_json::{json, Value};
use std::sync::LazyLock;

struct Causa {
    re: Regex,
    id: &'static str,
    t: &'static str,
    d: &'static str,
}
static CAUSAS: LazyLock<Vec<Causa>> = LazyLock::new(|| {
    let c = |re: &str, id, t, d| Causa { re: Regex::new(&format!("(?i){re}")).expect("expresión fija"), id, t, d };
    vec![
        c(r"OutOfMemoryError|Could not reserve enough space|There is insufficient memory|GC overhead limit", "ram", "Falta de memoria RAM",
          "Minecraft se quedó sin memoria. Sube la RAM en las opciones de la instancia o en Ajustes → Juego. Con muchos mods suelen hacer falta 6–8 GB (sin pasarte de la RAM libre de tu PC)."),
        c(r"UnsupportedClassVersionError|class file version|compiled by a more recent version of the Java|Unrecognized (VM )?option|Could not create the Java Virtual Machine|Invalid maximum heap size|Unable to access jarfile|Error: Could not find or load main class|requires Java \d+", "java", "Java equivocado o argumentos JVM no válidos",
          "La versión de Java no sirve para esta versión de Minecraft o algún argumento JVM está mal. Deja la ruta de Java vacía (Java automático) y revisa los argumentos JVM en Ajustes → Juego."),
        c(r#"Mixin apply failed|MixinApplyError|InvalidMixinException|MixinTransformerError|ModResolutionException|Incompatible mod set|Missing or unsupported mandatory dependencies|requires (any version of )?(mod )?['"\w .-]+|depends on|Duplicate mods? found|duplicate mod|ModLoadingException|NoSuchMethodError|NoSuchFieldError|NoClassDefFoundError|ClassNotFoundException|Mod .+ was not loaded|FormattedException"#, "mods", "Mod incompatible o que falta",
          "Algún mod no es compatible con esta versión, falta otro mod que necesita (por ejemplo Fabric API) o hay mods repetidos. Prueba a desactivar los últimos mods que añadiste desde el gestor de mods de la instancia."),
        c(r"Invalid session|Failed to verify username|Authentication servers|Bad login|401 Unauthorized", "auth", "Problema con la cuenta",
          "La sesión de Microsoft ha caducado o los servidores de Mojang no responden. Vuelve a iniciar sesión en Ajustes → Cuenta."),
        // «OpenGL» a secas no vale: sale en cualquier arranque normal y culparía siempre a la gráfica
        c(r"GLFW error|Pixel format not accepted|Failed to create window|Couldn't set pixel format|EXCEPTION_ACCESS_VIOLATION|opengl32\.dll|OpenGL error|GL_INVALID_|Failed to (initialize|create) (GLFW|OpenGL|SDL)|nvoglv|nvlddmkm|atio6axx|ig[0-9a-z]*icd(32|64)", "gpu", "Problema gráfico",
          "Falló la tarjeta gráfica o el modo de ventana. Actualiza los drivers de tu GPU y desactiva mods de rendimiento o shaders para comprobar."),
    ]
});
static GPU_DLL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)nvoglv|nvlddmkm|nvwgf|nvd3d|atio6axx|atioglxx|amdxx|amdvlk|ig[0-9a-z]*icd(32|64)|iris|igd[0-9a-z]*|opengl32|vulkan-1|dxgi|d3d1[012]").expect("expresión fija"));
static MODULO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^#\s*C\s+\[([^\]+]+)").expect("expresión fija"));

fn pista(l: &str) -> String {
    l.trim().chars().take(220).collect()
}

pub fn diagnosticar(l: &[String], code: Option<i32>) -> Value {
    // En un fallo nativo Java escribe «Problematic frame: C [módulo.dll+0x…]»: dice si fue la gráfica o no
    if l.iter().any(|x| x.contains("A fatal error has been detected by the Java Runtime Environment") || x.contains("EXCEPTION_ACCESS_VIOLATION")) {
        if let Some((x, m)) = l.iter().find_map(|x| MODULO.captures(x).map(|c| (x, c[1].to_string()))) {
            return if GPU_DLL.is_match(&m) {
                json!({"id": "gpu", "t": "Problema gráfico", "d": format!("El fallo vino del controlador de la tarjeta gráfica ({m}). Prueba a reinstalar el driver en limpio, a quitar mods de rendimiento o shaders y a lanzar con la gráfica integrada para comparar."), "hint": pista(x)})
            } else {
                json!({"id": "native", "t": "Fallo nativo de Java", "d": format!("Java se cerró de golpe dentro de «{m}». No parece la gráfica: puede ser un mod con código nativo, un antivirus o un Java dañado."), "hint": pista(x)})
            };
        }
    }
    for c in CAUSAS.iter() {
        if let Some(x) = l.iter().find(|x| c.re.is_match(x)) {
            return json!({"id": c.id, "t": c.t, "d": c.d, "hint": pista(x)});
        }
    }
    let cd = code.map(|c| format!(" (código de salida 0x{:X})", c as u32)).unwrap_or_default();
    let nativo = code.is_some_and(|c| c as u32 >= 0xC000_0000);
    let d = if nativo {
        format!("Minecraft se cerró de golpe sin escribir ningún error{cd}: es un fallo nativo (memoria, controlador de la gráfica, antivirus o un mod con código nativo). ")
    } else {
        format!("Minecraft se cerró de forma inesperada{cd} y el registro no muestra un error claro. ")
    };
    json!({"id": "unknown", "t": if nativo { "Cierre brusco de Minecraft" } else { "Causa desconocida" },
           "d": d + "Mira las últimas líneas del registro; si usas mods, prueba sin ellos para descartar un conflicto.", "hint": ""})
}

#[cfg(test)]
mod tests {
    use super::*;
    fn id(l: &[&str], c: i32) -> String {
        diagnosticar(&l.iter().map(|x| x.to_string()).collect::<Vec<_>>(), Some(c))["id"].as_str().unwrap().into()
    }
    #[test]
    fn causas() {
        assert_eq!(id(&["x", "java.lang.OutOfMemoryError: Java heap space"], 1), "ram");
        assert_eq!(id(&["java.lang.UnsupportedClassVersionError: a"], 1), "java");
        assert_eq!(id(&["Mod 'A' requires Java 21"], 1), "java");
        assert_eq!(id(&["Incompatible mod set!"], 1), "mods");
        assert_eq!(id(&["GLFW error 65542"], 1), "gpu");
        assert_eq!(id(&["EXCEPTION_ACCESS_VIOLATION", "# C  [nvoglv64.dll+0x1]"], 1), "gpu");
        assert_eq!(id(&["EXCEPTION_ACCESS_VIOLATION", "# C  [otra.dll+0x1]"], 1), "native");
        assert_eq!(id(&["Using graphics backend OpenGL 4.6"], 1), "unknown");
        let v = diagnosticar(&[], Some(0xC0000005u32 as i32));
        assert!(v["d"].as_str().unwrap().contains("0xC0000005"));
        assert_eq!(v["t"], "Cierre brusco de Minecraft");
    }
}
