//! Convierte la salida de Minecraft (con la configuración oficial de Mojang son sucesos en XML) en líneas normales de consola.
use crate::sistema::hora;

#[derive(Default)]
pub struct Conversor {
    dentro: bool,
    cabecera: String,
    texto: String,
}

fn atributo<'a>(l: &'a str, k: &str) -> &'a str {
    let i = match l.find(&format!(" {k}=\"")) {
        Some(i) => i + k.len() + 3,
        None => return "",
    };
    l[i..].split('"').next().unwrap_or("")
}
fn sin_entidades(t: &str) -> String {
    t.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

impl Conversor {
    /// Una línea de entrada puede dar ninguna, una o varias de salida.
    pub fn linea(&mut self, l: &str) -> Vec<String> {
        let t = l.trim_start();
        if !self.dentro {
            if !t.starts_with("<log4j:Event") {
                return vec![l.to_string()];
            }
            self.dentro = true;
            self.texto.clear();
            let (h, m, s) = { let h = hora(); (h.3, h.4, h.5) };
            self.cabecera = format!("[{h:02}:{m:02}:{s:02}] [{}/{}]: ", sin_entidades(atributo(t, "thread")), atributo(t, "level"));
            return vec![];
        }
        if let Some(i) = t.find("</log4j:Event>") {
            self.texto.push_str(&t[..i]);
            self.dentro = false;
            return self.soltar();
        }
        self.texto.push_str(if self.texto.is_empty() { t } else { l });
        self.texto.push('\n');
        // un suceso que nunca se cierra no puede tragarse el registro entero
        if self.texto.len() > 200_000 {
            self.dentro = false;
            return self.soltar();
        }
        vec![]
    }
    /// Lo que quedara a medias cuando el juego se cierra.
    pub fn fin(&mut self) -> Vec<String> {
        if std::mem::take(&mut self.dentro) { self.soltar() } else { vec![] }
    }
    fn soltar(&mut self) -> Vec<String> {
        let mut t = std::mem::take(&mut self.texto);
        for x in ["<log4j:Message><![CDATA[", "<log4j:Throwable><![CDATA[", "]]></log4j:Message>", "]]></log4j:Throwable>"] {
            t = t.replace(x, "");
        }
        let mut v: Vec<String> = t.lines().map(str::trim_end).filter(|x| !x.trim().is_empty()).map(String::from).collect();
        if let Some(p) = v.first_mut() {
            *p = format!("{}{}", self.cabecera, p.trim_start());
        }
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sucesos_xml() {
        let mut c = Conversor::default();
        let mut out = vec![];
        for l in [
            "normal",
            "<log4j:Event logger=\"a\" timestamp=\"1\" level=\"INFO\" thread=\"Render thread\">",
            "  <log4j:Message><![CDATA[Hola <mundo>]]></log4j:Message>",
            "</log4j:Event>",
            "<log4j:Event logger=\"a\" timestamp=\"1\" level=\"ERROR\" thread=\"main\">",
            "  <log4j:Message><![CDATA[Fallo]]></log4j:Message>",
            "  <log4j:Throwable><![CDATA[java.lang.X: y",
            "\tat a.b(C.java:1)",
            "]]></log4j:Throwable>",
            "</log4j:Event>",
        ] {
            out.extend(c.linea(l));
        }
        assert_eq!(out[0], "normal");
        assert!(out[1].ends_with("[Render thread/INFO]: Hola <mundo>"), "{out:?}");
        assert!(out[2].ends_with("[main/ERROR]: Fallo"));
        assert_eq!(out[3], "  java.lang.X: y");
        assert_eq!(out[4], "\tat a.b(C.java:1)");
        assert_eq!(out.len(), 5);
        c.linea("<log4j:Event level=\"INFO\" thread=\"a\">");
        c.linea("<log4j:Message><![CDATA[a medias");
        assert_eq!(c.fin().len(), 1);
    }
}
