//! Mette l'icona dentro l'eseguibile di Windows, così compare in Esplora file e nella barra.

fn main() {
    println!("cargo:rerun-if-changed=risorse/icona.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut risorse = winresource::WindowsResource::new();
        risorse.set_icon("risorse/icona.ico");
        risorse.set("ProductName", "Pagine");
        risorse.set("FileDescription", "Pagine");
        if let Err(errore) = risorse.compile() {
            // Senza gli strumenti di Windows l'app si compila lo stesso, solo senza icona.
            println!("cargo:warning=Icona non inserita nell'eseguibile: {errore}");
        }
    }
}
