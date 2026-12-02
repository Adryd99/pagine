//! Verifica che il motore riesca ad avviare un comando del sistema e a leggerne la risposta.
//! Su Windows molti comandi sono file `.cmd`: questo esempio controlla che partano lo stesso.
//!
//! Uso: `cargo run -p pagine_motore --example prova_comando -- claude --version`

use std::time::Duration;

use pagine_motore::agenti::esegui;

fn main() {
    let mut argomenti = std::env::args().skip(1);
    let Some(programma) = argomenti.next() else {
        eprintln!("Indica un comando, per esempio: claude --version");
        std::process::exit(2);
    };
    let resto: Vec<String> = argomenti.collect();
    let r = esegui(&programma, &resto, None, "", Duration::from_secs(60));
    println!("codice: {}", r.codice);
    println!("uscita: {}", r.uscita.trim());
    if !r.errori.trim().is_empty() {
        println!("errori: {}", r.errori.trim());
    }
}
