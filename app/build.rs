//! Comprime los idiomas y pone el icono y los datos del programa en el .exe.
use std::io::Write;
use std::path::PathBuf;

fn main() {
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let mut o = String::from("static COMPRIMIDOS: &[(&str, &[u8])] = &[\n");
    println!("cargo:rerun-if-changed=idiomas");
    for l in ["es-419", "en", "fr", "de", "it", "pt-BR", "pt"] {
        let t = std::fs::read(format!("idiomas/{l}.json")).unwrap();
        let v: serde_json::Map<String, serde_json::Value> = serde_json::from_slice(&t).unwrap_or_else(|e| panic!("idiomas/{l}.json: {e}"));
        let t = v.iter().map(|(k, v)| format!("{k}\u{2}{}", v.as_str().unwrap_or(""))).collect::<Vec<_>>().join("\u{1}");
        let mut z = flate2::write::DeflateEncoder::new(vec![], flate2::Compression::best());
        z.write_all(t.as_bytes()).unwrap();
        let f = out.join(format!("{l}.z"));
        std::fs::write(&f, z.finish().unwrap()).unwrap();
        o += &format!("({l:?}, include_bytes!({:?})),\n", f);
    }
    std::fs::write(out.join("idiomas.rs"), o + "];\n").unwrap();

    println!("cargo:rerun-if-changed=iconos/nova.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let v = std::env::var("CARGO_PKG_VERSION").unwrap();
        let ico = std::env::current_dir().unwrap().join("iconos/nova.ico").display().to_string().replace('\\', "/");
        let man = out.join("nova.manifest");
        std::fs::write(&man, r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
<dependency><dependentAssembly><assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/></dependentAssembly></dependency>
<trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges><requestedExecutionLevel level="asInvoker" uiAccess="false"/></requestedPrivileges></security></trustInfo>
<compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application><supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/></application></compatibility>
</assembly>"#).unwrap();
        let rc = out.join("nova.rc");
        std::fs::write(&rc, format!("1 ICON \"{ico}\"\n1 24 \"{}\"\n1 VERSIONINFO\nFILEVERSION {n}\nPRODUCTVERSION {n}\nBEGIN\nBLOCK \"StringFileInfo\"\nBEGIN\nBLOCK \"040A04B0\"\nBEGIN\nVALUE \"FileDescription\", \"Nova Launcher Rust\"\nVALUE \"ProductName\", \"Nova Launcher Rust\"\nVALUE \"CompanyName\", \"JustMarcoDev\"\nVALUE \"FileVersion\", \"{v}\"\nVALUE \"ProductVersion\", \"{v}\"\nEND\nEND\nBLOCK \"VarFileInfo\"\nBEGIN\nVALUE \"Translation\", 0x040A, 1200\nEND\nEND\n", man.display().to_string().replace('\\', "/"), n = v.replace('.', ",") + ",0")).unwrap();
        embed_resource::compile(&rc, embed_resource::NONE).manifest_required().unwrap();
    }
}
