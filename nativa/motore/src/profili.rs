//! Un profilo dice come si scrive e come si controlla il codice per un certo motore di gioco.
//!
//! - `ferro`: l'engine Ferro (Rust). Scritto leggendo l'engine, non ancora provato con un agente vero.
//! - `node`: JavaScript, per fare prove veloci senza engine. Richiede Node installato.
//! - `prova`: nessun linguaggio. Serve ai test del motore e a provare l'app senza nient'altro.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::agenti::esegui;
use crate::progetto::{Config, ConfigFerro, Valori};
use crate::{Errore, Esito};

const MEZZ_ORA: Duration = Duration::from_secs(30 * 60);

/// Come si esegue il controllo di una pagina.
pub enum Controllo {
    /// Un comando da lanciare: passa se esce con codice zero.
    Comando { programma: String, argomenti: Vec<String>, cartella: Option<PathBuf>, attesa: Duration },
    /// Un controllo fatto dal motore stesso, senza lanciare nulla.
    Interno(fn(&Path) -> (bool, String)),
    /// Non c'è modo di eseguirlo.
    Nessuno,
}

/// Cartelle e comandi in più concessi all'agente che lavora nella build.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PermessiAgente {
    pub cartelle_extra: Vec<PathBuf>,
    pub comandi: Vec<String>,
}

/// Un modulo già collegato: l'indirizzo della pagina e il nome del suo modulo.
#[derive(Debug, Clone, PartialEq)]
pub struct Modulo {
    pub id: String,
    pub slug: String,
}

pub trait Profilo: Send + Sync {
    fn nome(&self) -> &'static str;
    fn regole_scrittura(&self, modulo: &str, config: &Config) -> Esito<Vec<String>>;
    fn regole_controllo(&self, modulo: &str, config: &Config) -> Esito<Vec<String>>;
    /// Dove va il file dei controlli di una pagina, dentro la build.
    fn file_controllo(&self, modulo: &str) -> String;
    fn controllo(&self, file: &str, config: &Config) -> Esito<Controllo>;
    /// I file che appartengono al motore: gli agenti non possono toccarli.
    fn supporto(&self, valori: &Valori, moduli: &[Modulo], config: &Config) -> Esito<Vec<(String, String)>>;

    /// Dove sta il codice. Di solito `<progetto>/build`.
    fn cartella_build(&self, radice: &Path, _config: &Config) -> Esito<PathBuf> {
        Ok(radice.join("build"))
    }

    /// Cosa fare prima della prima build.
    fn prepara(&self, _config: &Config, _dir_build: &Path, _log: &mut dyn FnMut(&str)) -> Esito<()> {
        Ok(())
    }

    fn permessi_agente(&self, _config: &Config) -> Esito<PermessiAgente> {
        Ok(PermessiAgente::default())
    }

    /// Se, a pagine costruite, il coordinatore mette insieme il gioco intero.
    fn mette_insieme(&self) -> bool {
        true
    }
}

pub fn profilo_di(config: &Config) -> Esito<Box<dyn Profilo>> {
    match config.motore() {
        "node" => Ok(Box::new(Node)),
        "ferro" => Ok(Box::new(Ferro)),
        "prova" => Ok(Box::new(Prova)),
        "codice" => Ok(Box::new(CodiceEsistente)),
        altro => Err(Errore(format!(
            "Motore sconosciuto: \"{altro}\". Quelli disponibili sono: ferro, node, prova, codice."
        ))),
    }
}

/// Profilo per un progetto di gioco già esistente in qualsiasi linguaggio/engine (Rust, Godot, Unity, TS, C++, ecc.).
pub struct CodiceEsistente;

impl Profilo for CodiceEsistente {
    fn nome(&self) -> &'static str {
        "Codice esistente"
    }

    fn regole_scrittura(&self, _: &str, _: &Config) -> Esito<Vec<String>> {
        Ok(vec![
            "Rispetta il linguaggio, la struttura delle cartelle, le convenzioni e il sistema di build già presenti nel progetto.".into(),
            "Prima di modificare, leggi i file esistenti correlati per integrarti in modo pulito e coerente.".into(),
            "Per i valori regolabili dall'IDE (`valori.json` nella radice del progetto, formato `{ \"dominio/pagina\": { \"chiave\": { \"etichetta\", \"valore\", \"min\", \"max\", \"da\" } } }`): quando la persona chiede un parametro configurabile dall'IDE, collegalo nel codice leggendo quel valore da `valori.json` (con fallback sicuro al valore di default se il file o la chiave mancano) e dichiaralo nella risposta JSON sotto `valori`.".into(),
            "Non sovrascrivere o eliminare file non correlati alla richiesta e verifica che il progetto compili/funzioni dopo le modifiche.".into(),
        ])
    }

    fn regole_controllo(&self, _: &str, _: &Config) -> Esito<Vec<String>> {
        Ok(vec!["Scrivi test coerenti con il framework di test già usato dal progetto.".into()])
    }

    fn file_controllo(&self, modulo: &str) -> String {
        format!("tests/{modulo}.test")
    }

    fn controllo(&self, _: &str, _: &Config) -> Esito<Controllo> {
        Ok(Controllo::Nessuno)
    }

    fn supporto(&self, _: &Valori, _: &[Modulo], _: &Config) -> Esito<Vec<(String, String)>> {
        Ok(Vec::new())
    }

    fn permessi_agente(&self, config: &Config) -> Esito<PermessiAgente> {
        let mut permessi = PermessiAgente {
            cartelle_extra: Vec::new(),
            comandi: vec![
                "Bash(cargo check:*)".to_string(),
                "Bash(cargo test:*)".to_string(),
                "Bash(cargo build:*)".to_string(),
                "Bash(node --test:*)".to_string(),
                "Bash(npm test:*)".to_string(),
                "Bash(npm run:*)".to_string(),
            ],
        };
        if let Some(f) = &config.ferro {
            if !f.radice.trim().is_empty() {
                permessi.cartelle_extra.push(PathBuf::from(&f.radice));
            }
        }
        Ok(permessi)
    }
}

fn valori_json(valori: &Valori) -> Esito<String> {
    Ok(format!("{}\n", serde_json::to_string_pretty(valori)?))
}

// ---------------------------------------------------------------- prova

/// Nessun linguaggio: il codice è un file di testo e il controllo lo fa il motore.
pub struct Prova;

fn controllo_di_prova(file: &Path) -> (bool, String) {
    match fs::read_to_string(file) {
        Ok(testo) if testo.contains("FALLISCE") => (false, "Il controllo dice FALLISCE.".to_string()),
        Ok(_) => (true, String::new()),
        Err(e) => (false, format!("Non riesco a leggere il controllo: {e}")),
    }
}

impl Profilo for Prova {
    // Il profilo di prova serve a provare il motore pagina per pagina: l'insieme va chiesto.
    fn mette_insieme(&self) -> bool {
        false
    }

    fn nome(&self) -> &'static str {
        "Prova (nessun linguaggio)"
    }
    fn regole_scrittura(&self, _: &str, _: &Config) -> Esito<Vec<String>> {
        Ok(vec!["Scrivi un file di testo che descrive cosa fa la pagina.".to_string()])
    }
    fn regole_controllo(&self, _: &str, _: &Config) -> Esito<Vec<String>> {
        Ok(vec!["Scrivi un file di testo con una riga per ogni punto.".to_string()])
    }
    fn file_controllo(&self, modulo: &str) -> String {
        format!("controlli/{modulo}.txt")
    }
    fn controllo(&self, _: &str, _: &Config) -> Esito<Controllo> {
        Ok(Controllo::Interno(controllo_di_prova))
    }
    fn supporto(&self, valori: &Valori, _: &[Modulo], _: &Config) -> Esito<Vec<(String, String)>> {
        Ok(vec![("valori.json".to_string(), valori_json(valori)?)])
    }
}

// ---------------------------------------------------------------- node

pub struct Node;

const SUPPORTO_VALORI_NODE: &str = r#"// File scritto dal motore delle pagine: non modificarlo.
// Legge i cursori da valori.json ogni volta che il programma parte.
import fs from 'node:fs';

const dati = JSON.parse(fs.readFileSync(new URL('./valori.json', import.meta.url), 'utf8'));

export function valore(pagina, chiave) {
  const voce = dati?.[pagina]?.[chiave];
  if (voce === undefined) throw new Error(`Valore mancante: ${pagina} / ${chiave}`);
  return voce.valore;
}
"#;

impl Profilo for Node {
    fn nome(&self) -> &'static str {
        "JavaScript (Node.js)"
    }
    fn regole_scrittura(&self, _: &str, _: &Config) -> Esito<Vec<String>> {
        Ok(vec![
            "Scrivi moduli JavaScript moderni con estensione .mjs (import ed export).".into(),
            "Nessuna dipendenza esterna: solo ciò che offre Node.js.".into(),
            "Esporta funzioni e classi con nomi chiari, così che si possano provare da fuori.".into(),
            "I numeri regolabili non si scrivono mai nel codice. Si leggono così: import { valore } from './_valori.mjs'; valore('<pagina>', '<chiave>'). Leggili nel momento in cui servono, non una volta sola all'avvio.".into(),
        ])
    }
    fn regole_controllo(&self, _: &str, _: &Config) -> Esito<Vec<String>> {
        Ok(vec![
            "Usa node:test e node:assert/strict.".into(),
            "Importa il codice con percorsi relativi, per esempio '../armi_pugnale.mjs'.".into(),
            "Per i numeri regolabili usa valore() da '../_valori.mjs', mai numeri fissi.".into(),
            "Un punto che descrive una sensazione, un aspetto o un carattere non si può controllare da solo: scrivilo come test.skip, con il nome del punto.".into(),
        ])
    }
    fn file_controllo(&self, modulo: &str) -> String {
        format!("controlli/{modulo}.test.mjs")
    }
    fn controllo(&self, file: &str, _: &Config) -> Esito<Controllo> {
        Ok(Controllo::Comando {
            programma: "node".into(),
            argomenti: vec!["--test".into(), file.into()],
            cartella: None,
            attesa: Duration::from_secs(120),
        })
    }
    fn supporto(&self, valori: &Valori, _: &[Modulo], _: &Config) -> Esito<Vec<(String, String)>> {
        Ok(vec![
            ("valori.json".to_string(), valori_json(valori)?),
            ("_valori.mjs".to_string(), SUPPORTO_VALORI_NODE.to_string()),
        ])
    }
}

// ---------------------------------------------------------------- ferro

pub struct Ferro;

fn config_ferro(config: &Config) -> Esito<&ConfigFerro> {
    let f = config.ferro.as_ref().ok_or_else(|| {
        Errore::nuovo(
            "In progetto.json manca la voce \"ferro\": { \"radice\": \"<cartella di Ferro>\", \"gioco\": \"<nome del gioco>\" }.",
        )
    })?;
    if !nome_gioco_valido(&f.gioco) {
        return Err(Errore(format!(
            "Il nome del gioco \"{}\" non va bene: solo lettere minuscole, cifre e trattini bassi, e deve iniziare con una lettera.",
            f.gioco
        )));
    }
    Ok(f)
}

pub fn nome_gioco_valido(nome: &str) -> bool {
    let mut caratteri = nome.chars();
    matches!(caratteri.next(), Some(c) if c.is_ascii_lowercase())
        && caratteri.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// Un numero scritto come lo vuole Rust per un f32: sempre con il punto.
fn numero_rust(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{n:.1}")
    } else {
        format!("{n}")
    }
}

fn cargo_toml_ferro(gioco: &str) -> String {
    format!(
        r#"# Written by the pages engine: do not edit. Every engine crate is declared up front, so that
# no page needs to change this file.
[package]
name = "{gioco}"
description = "{gioco}: a game built on Ferro, generated from pages."
version.workspace = true
edition.workspace = true
rust-version.workspace = true
publish.workspace = true

[dependencies]
ferro_app.workspace = true
ferro_audio.workspace = true
ferro_core.workspace = true
ferro_ecs.workspace = true
ferro_input.workspace = true
ferro_physics.workspace = true
ferro_scene.workspace = true
ferro_ui.workspace = true
libm.workspace = true
schemars.workspace = true
serde.workspace = true
serde_json.workspace = true
thiserror.workspace = true
tracing.workspace = true

[dev-dependencies]
ferro_render.workspace = true
ferro_testkit.workspace = true
tempfile.workspace = true

[lints]
workspace = true
"#
    )
}

fn lib_rs_ferro(gioco: &str) -> String {
    format!(
        r#"//! {gioco}: a game built on Ferro, generated from pages.
//!
//! Written by the pages engine: do not edit. Each page lives in its own module under
//! [`pagine`]; [`GAME`] is what the `ferro` CLI links.

use ferro_app::{{AppBuilder, Game}};

pub mod pagine;

/// The game, as the CLI and the tests use it.
pub const GAME: Game = Game {{
    name: "{gioco}",
    description: "{gioco}: a game built on Ferro, generated from pages",
    content_dir: concat!(env!("CARGO_MANIFEST_DIR"), "/content"),
    setup,
}};

/// Registers what every page declares, in a fixed order.
pub fn setup(builder: &mut AppBuilder) {{
    pagine::setup_all(builder);
}}
"#
    )
}

fn mod_rs_ferro(moduli: &[Modulo]) -> String {
    let mut testo = String::from(
        "//! The pages of the game, one module each. Written by the pages engine: do not edit.\n\nuse ferro_app::AppBuilder;\n\n/// The tunable values of the pages.\npub mod valori;\n",
    );
    for m in moduli {
        testo.push_str(&format!("/// The page `{}`.\npub mod {};\n", m.id, m.slug));
    }
    testo.push_str("\n/// Calls the `setup` of every page, in alphabetical order of its module.\n");
    if moduli.is_empty() {
        testo.push_str("pub fn setup_all(_builder: &mut AppBuilder) {}\n");
    } else {
        testo.push_str("pub fn setup_all(builder: &mut AppBuilder) {\n");
        for m in moduli {
            testo.push_str(&format!("    {}::setup(builder);\n", m.slug));
        }
        testo.push_str("}\n");
    }
    testo
}

fn valori_rs_ferro(valori: &Valori) -> Esito<String> {
    let mut rami = Vec::new();
    for (pagina, cursori) in valori {
        for (chiave, cursore) in cursori {
            if !cursore.valore.is_finite() {
                continue;
            }
            rami.push(format!(
                "        ({}, {}) => Some({}),",
                serde_json::to_string(pagina)?,
                serde_json::to_string(chiave)?,
                numero_rust(cursore.valore)
            ));
        }
    }
    let corpo = if rami.is_empty() {
        "    let _ = (pagina, chiave);\n    None".to_string()
    } else {
        format!("    match (pagina, chiave) {{\n{}\n        _ => None,\n    }}", rami.join("\n"))
    };
    Ok(format!(
        "//! The tunable values of the pages. Written by the pages engine from `valori.json`: do not\n//! edit. Changing a slider rewrites this file; no page is rebuilt.\n\n/// The value of a slider, by page and key; `None` when there is no such slider.\npub fn valore(pagina: &str, chiave: &str) -> Option<f32> {{\n{corpo}\n}}\n"
    ))
}

impl Profilo for Ferro {
    fn nome(&self) -> &'static str {
        "Ferro (Rust)"
    }

    fn cartella_build(&self, _radice: &Path, config: &Config) -> Esito<PathBuf> {
        let f = config_ferro(config)?;
        Ok(PathBuf::from(&f.radice).join("games").join(&f.gioco))
    }

    // Un gioco Ferro nasce con "ferro new", che lo collega anche alla riga di comando dell'engine.
    fn prepara(&self, config: &Config, dir_build: &Path, log: &mut dyn FnMut(&str)) -> Esito<()> {
        let f = config_ferro(config)?;
        if dir_build.join("Cargo.toml").exists() {
            return Ok(());
        }
        log(&format!("creo il gioco \"{}\" in Ferro (la prima volta richiede qualche minuto)", f.gioco));
        let r = esegui("cargo", &["ferro".into(), "new".into(), f.gioco.clone()], Some(Path::new(&f.radice)), "", MEZZ_ORA);
        if r.codice != 0 {
            let testo = format!("{}\n{}", r.uscita, r.errori);
            return Err(Errore(format!("Non riesco a creare il gioco in Ferro:\n{}", coda(testo.trim(), 1500))));
        }
        Ok(())
    }

    fn permessi_agente(&self, config: &Config) -> Esito<PermessiAgente> {
        let f = config_ferro(config)?;
        let g = &f.gioco;
        Ok(PermessiAgente {
            cartelle_extra: vec![PathBuf::from(&f.radice)],
            comandi: vec![
                format!("Bash(cargo check -p {g}:*)"),
                format!("Bash(cargo test -p {g}:*)"),
                "Bash(cargo ferro schema:*)".to_string(),
                format!("Bash(cargo ferro --game {g} validate:*)"),
                format!("Bash(cargo ferro --game {g} sim:*)"),
                format!("Bash(cargo ferro --game {g} inspect:*)"),
            ],
        })
    }

    fn regole_scrittura(&self, modulo: &str, config: &Config) -> Esito<Vec<String>> {
        let gioco = &config_ferro(config)?.gioco;
        Ok(vec![
            "Prima di scrivere leggi ../../CLAUDE.md (le regole dell'engine) e il CLAUDE.md di questa cartella. Valgono tutte, in particolare quelle sul determinismo.".into(),
            "Non scrivere le API dell'engine a memoria: leggi il sorgente in ../../crates e prendi come esempio il gioco ../angle_trainer.".into(),
            format!("Il codice della pagina sta in un solo modulo: src/pagine/{modulo}.rs. Deve esporre `pub fn setup(builder: &mut AppBuilder)`, che registra componenti, eventi e sistemi della pagina."),
            "Il motore delle pagine collega il modulo da solo. Non modificare src/lib.rs, src/pagine/mod.rs, src/pagine/valori.rs e Cargo.toml.".into(),
            format!("I contenuti della pagina (prefab, materiali) stanno in content/, in file che iniziano con \"{modulo}\". Crea anche una scena di prova, content/scenes/{modulo}_prova.ron, con le entità della pagina: i controlli la useranno."),
            "I numeri regolabili non si scrivono mai nel codice. Si leggono con crate::pagine::valori::valore(\"<pagina>\", \"<chiave>\"), che restituisce Option<f32>.".into(),
            "Per usare ciò che un'altra pagina ha già definito, importalo dal suo modulo: crate::pagine::<modulo>.".into(),
            "Codice, commenti e messaggi in inglese. Niente unwrap(). Ogni elemento pubblico ha un commento di documentazione.".into(),
            format!("Prima di finire verifica che compili (cargo check -p {gioco}) e che i contenuti siano validi (cargo ferro --game {gioco} validate). I formati si leggono con cargo ferro schema."),
        ])
    }

    fn regole_controllo(&self, modulo: &str, config: &Config) -> Esito<Vec<String>> {
        let gioco = &config_ferro(config)?.gioco;
        Ok(vec![
            "Scrivi un test di integrazione Rust: un #[test] per ogni punto, con un nome in inglese e il punto originale in un commento sopra.".into(),
            format!("Fai girare il gioco senza finestra, come fa tests/smoke.rs (GAME.scene_app e run_headless), sulla scena content/scenes/{modulo}_prova.ron, e leggi lo stato che ne risulta."),
            "Non scrivere le API dell'engine a memoria: leggi ../../crates/ferro_app, ../../crates/ferro_testkit e, come esempio, ../angle_trainer/tests.".into(),
            "Per i numeri regolabili usa valore() del modulo pagine::valori del gioco, mai numeri fissi.".into(),
            "Puoi scrivere un solo file: usa solo scene e contenuti che esistono già.".into(),
            "Un punto che descrive una sensazione, un aspetto o un carattere non si può controllare da solo: scrivilo come #[test] con #[ignore = \"da provare a mano\"].".into(),
            format!("Puoi verificare che il test compili con: cargo test -p {gioco} --no-run."),
        ])
    }

    fn file_controllo(&self, modulo: &str) -> String {
        format!("tests/pagina_{modulo}.rs")
    }

    fn controllo(&self, file: &str, config: &Config) -> Esito<Controllo> {
        let f = config_ferro(config)?;
        let nome = Path::new(file).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        Ok(Controllo::Comando {
            programma: "cargo".into(),
            argomenti: vec!["test".into(), "-p".into(), f.gioco.clone(), "--test".into(), nome],
            cartella: Some(PathBuf::from(&f.radice)),
            attesa: MEZZ_ORA,
        })
    }

    fn supporto(&self, valori: &Valori, moduli: &[Modulo], config: &Config) -> Esito<Vec<(String, String)>> {
        let gioco = &config_ferro(config)?.gioco;
        Ok(vec![
            ("Cargo.toml".to_string(), cargo_toml_ferro(gioco)),
            ("src/lib.rs".to_string(), lib_rs_ferro(gioco)),
            ("src/pagine/mod.rs".to_string(), mod_rs_ferro(moduli)),
            ("src/pagine/valori.rs".to_string(), valori_rs_ferro(valori)?),
        ])
    }
}

/// Gli ultimi caratteri di un testo lungo, senza spezzare una lettera.
pub fn coda(testo: &str, massimo: usize) -> String {
    let caratteri: Vec<char> = testo.chars().collect();
    if caratteri.len() <= massimo {
        testo.to_string()
    } else {
        caratteri[caratteri.len() - massimo..].iter().collect()
    }
}
