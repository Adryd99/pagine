//! Lettura di un progetto: pagine, domini, relazioni, impronte e cursori.
//! Qui non c'è nessuna AI: solo file di testo.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{Errore, Esito};

pub const CARTELLA_RELAZIONI: &str = "relazioni";
pub const DOMINIO_GENERALE: &str = "generale";

// ---------------------------------------------------------------- configurazione

/// Modello e livello di impegno scelti per un tipo di lavoro. Ciò che manca vale come il generale.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SceltaLavoro {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modello: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub impegno: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct ConfigAgente {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tipo: Option<String>,
    /// Il modello per tutti i lavori, se un lavoro non ne sceglie uno suo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modello: Option<String>,
    /// Il livello di impegno per tutti i lavori: low, medium, high, xhigh, max.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub impegno: Option<String>,
    /// Scelte diverse per tipo di lavoro: `chat`, `riepilogo`, `codice`, `controlli`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub lavori: BTreeMap<String, SceltaLavoro>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comando: Option<String>,
    /// Voci che il motore non conosce: si conservano quando il file viene riscritto.
    #[serde(flatten)]
    pub altro: BTreeMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ConfigFerro {
    pub radice: String,
    pub gioco: String,
}

/// Configurazione locale di NVIDIA Kimodo (versione AMD Vulkan `kimodo.cpp` o ROCm Python).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct ConfigKimodo {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radice: Option<String>,
    /// `"vulkan"` (kimodo.cpp AMD), `"rocm"` (kimodo Python AMD), oppure `"cpu"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backend: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub passi: Option<u32>,
    #[serde(default)]
    pub esporta_fbx: bool,
}

/// Il contenuto di `progetto.json`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Config {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nome: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motore: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agente: Option<ConfigAgente>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ferro: Option<ConfigFerro>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kimodo: Option<ConfigKimodo>,
    /// Cartella del codice di un progetto già esistente importato in Pagine (assoluta o relativa al progetto).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codice: Option<String>,
    /// Le pagine che sono documenti (visione, stile, appunti): si leggono, ma non diventano codice.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub documenti: Vec<String>,
    /// Se, a pagine costruite, il coordinatore mette insieme il gioco intero.
    /// Se manca decide il motore di gioco.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub insieme: Option<bool>,
    /// Voci che il motore non conosce: si conservano quando il file viene riscritto.
    #[serde(flatten)]
    pub altro: BTreeMap<String, serde_json::Value>,
}

impl Config {
    pub fn motore(&self) -> &str {
        self.motore.as_deref().unwrap_or("node")
    }
}

// ---------------------------------------------------------------- pagine

#[derive(Debug, Clone, PartialEq)]
pub struct Pagina {
    /// L'indirizzo: `dominio/nome`.
    pub id: String,
    pub dominio: String,
    pub testo: String,
    /// Cambia solo se cambia il testo.
    pub impronta_testo: String,
    /// Cambia se cambia il testo oppure una relazione del suo dominio.
    pub impronta: String,
    /// Gli indirizzi delle relazioni che toccano il suo dominio.
    pub relazioni: Vec<String>,
    /// Un documento si legge ma non diventa codice: la build lo salta.
    pub documento: bool,
}

impl Pagina {
    /// Il nome senza il dominio davanti.
    pub fn nome(&self) -> &str {
        self.id.strip_prefix(&format!("{}/", self.dominio)).unwrap_or(&self.id)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Relazione {
    pub id: String,
    pub testo: String,
    /// I due domini che collega; vuoto se il nome non è `dominio-dominio`.
    pub domini: Vec<String>,
}

impl Relazione {
    pub fn nome(&self) -> &str {
        self.id.strip_prefix("relazioni/").unwrap_or(&self.id)
    }
}

#[derive(Debug, Clone)]
pub struct Progetto {
    pub radice: PathBuf,
    pub config: Config,
    pub pagine: Vec<Pagina>,
    pub relazioni: Vec<Relazione>,
    pub domini: Vec<String>,
}

impl Progetto {
    pub fn nome(&self) -> String {
        self.config.nome.clone().unwrap_or_else(|| {
            self.radice.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
        })
    }

    pub fn pagina(&self, id: &str) -> Esito<&Pagina> {
        let pulito = id.trim_start_matches('/').trim_end_matches(".md");
        self.pagine
            .iter()
            .find(|p| p.id == pulito)
            .ok_or_else(|| Errore(format!("Non trovo la pagina \"{pulito}\".")))
    }

    pub fn relazioni_di(&self, pagina: &Pagina) -> Vec<&Relazione> {
        self.relazioni.iter().filter(|r| pagina.relazioni.contains(&r.id)).collect()
    }
}

pub fn impronta(testo: &str) -> String {
    let digest = Sha256::digest(testo.as_bytes());
    digest.iter().take(8).map(|b| format!("{b:02x}")).collect()
}

fn normalizza(testo: &str) -> String {
    testo.replace("\r\n", "\n").trim().to_string()
}

/// Un nome sicuro per un file o un modulo, ricavato dall'indirizzo di una pagina.
pub fn slug(id: &str) -> String {
    let mut esito = String::new();
    let mut separatore = false;
    for c in id.chars() {
        if c.is_ascii_alphanumeric() {
            if separatore && !esito.is_empty() {
                esito.push('_');
            }
            separatore = false;
            esito.push(c.to_ascii_lowercase());
        } else {
            separatore = true;
        }
    }
    esito
}

fn elenca_md(cartella: &Path, base: &Path, trovati: &mut Vec<String>) -> Esito<()> {
    if !cartella.exists() {
        return Ok(());
    }
    for voce in fs::read_dir(cartella)? {
        let voce = voce?;
        let nome = voce.file_name().to_string_lossy().into_owned();
        if nome.starts_with('.') {
            continue;
        }
        let percorso = voce.path();
        if percorso.is_dir() {
            elenca_md(&percorso, base, trovati)?;
        } else if nome.to_lowercase().ends_with(".md") {
            let rel = percorso.strip_prefix(base).unwrap_or(&percorso);
            trovati.push(rel.to_string_lossy().replace('\\', "/"));
        }
    }
    Ok(())
}

/// Capisce quali due domini collega una relazione, dal nome del file.
fn domini_della_relazione(nome: &str, domini: &[String]) -> Vec<String> {
    for a in domini {
        for b in domini {
            if a != b && nome == format!("{a}-{b}") {
                return vec![a.clone(), b.clone()];
            }
        }
    }
    Vec::new()
}

pub fn leggi_config(radice: &Path) -> Esito<Config> {
    let file = radice.join("progetto.json");
    if !file.exists() {
        return Err(Errore(format!("Qui non c'è un progetto: manca il file {}", file.display())));
    }
    Ok(serde_json::from_str(&fs::read_to_string(file)?)?)
}

/// Dice se una pagina è un documento (si legge, non diventa codice) oppure no.
pub fn imposta_documento(radice: &Path, id: &str, documento: bool) -> Esito<()> {
    let mut config = leggi_config(radice)?;
    config.documenti.retain(|d| d != id);
    if documento {
        config.documenti.push(id.to_string());
        config.documenti.sort();
    }
    scrivi_config(radice, &config)
}

pub fn scrivi_config(radice: &Path, config: &Config) -> Esito<()> {
    fs::write(radice.join("progetto.json"), format!("{}\n", serde_json::to_string_pretty(config)?))?;
    Ok(())
}

pub fn carica_progetto(radice: &Path) -> Esito<Progetto> {
    let radice = assoluto(radice);
    let config = leggi_config(&radice)?;
    let dir_pagine = radice.join("pagine");

    let mut file = Vec::new();
    elenca_md(&dir_pagine, &dir_pagine, &mut file)?;
    file.sort();

    struct Grezza {
        id: String,
        dominio: String,
        testo: String,
    }
    let mut grezze = Vec::new();
    for rel in &file {
        let id = rel[..rel.len() - 3].to_string();
        let dominio = match id.split_once('/') {
            Some((primo, _)) => primo.to_string(),
            None => DOMINIO_GENERALE.to_string(),
        };
        let testo = normalizza(&fs::read_to_string(dir_pagine.join(rel))?);
        grezze.push(Grezza { id, dominio, testo });
    }

    let domini: Vec<String> = grezze
        .iter()
        .filter(|g| g.dominio != CARTELLA_RELAZIONI)
        .map(|g| g.dominio.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();

    let relazioni: Vec<Relazione> = grezze
        .iter()
        .filter(|g| g.dominio == CARTELLA_RELAZIONI)
        .map(|g| {
            let nome = g.id.split_once('/').map(|(_, n)| n).unwrap_or(&g.id);
            Relazione { id: g.id.clone(), testo: g.testo.clone(), domini: domini_della_relazione(nome, &domini) }
        })
        .collect();

    let pagine: Vec<Pagina> = grezze
        .iter()
        .filter(|g| g.dominio != CARTELLA_RELAZIONI)
        .map(|g| {
            let sue: Vec<&Relazione> = relazioni.iter().filter(|r| r.domini.contains(&g.dominio)).collect();
            let mut da_impronta = format!("testo\u{1}{}", g.testo);
            for r in &sue {
                da_impronta.push_str(&format!("\u{1}relazione\u{1}{}\u{1}{}", r.id, r.testo));
            }
            Pagina {
                id: g.id.clone(),
                dominio: g.dominio.clone(),
                testo: g.testo.clone(),
                impronta_testo: impronta(&g.testo),
                impronta: impronta(&da_impronta),
                relazioni: sue.iter().map(|r| r.id.clone()).collect(),
                documento: config.documenti.contains(&g.id),
            }
        })
        .collect();

    Ok(Progetto { radice, config, pagine, relazioni, domini })
}

/// Il percorso assoluto, senza chiedere al sistema di risolvere collegamenti.
pub fn assoluto(percorso: &Path) -> PathBuf {
    if percorso.is_absolute() {
        percorso.to_path_buf()
    } else {
        std::env::current_dir().map(|d| d.join(percorso)).unwrap_or_else(|_| percorso.to_path_buf())
    }
}

// ---------------------------------------------------------------- cursori

/// Un numero regolabile: danno, durata, velocità.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Cursore {
    pub etichetta: String,
    pub valore: f64,
    pub min: f64,
    pub max: f64,
    #[serde(default)]
    pub da: String,
}

/// Tutti i cursori del progetto: pagina -> chiave -> cursore.
pub type Valori = BTreeMap<String, BTreeMap<String, Cursore>>;

/// Un cursore proposto da un agente dopo aver letto una pagina.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct ValoreProposto {
    #[serde(default)]
    pub chiave: String,
    #[serde(default)]
    pub etichetta: String,
    #[serde(default)]
    pub valore: Option<f64>,
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
    #[serde(default)]
    pub da: String,
}

fn file_valori(radice: &Path) -> PathBuf {
    radice.join("valori.json")
}

pub fn leggi_valori(radice: &Path) -> Esito<Valori> {
    let file = file_valori(radice);
    if !file.exists() {
        return Ok(Valori::new());
    }
    Ok(serde_json::from_str(&fs::read_to_string(file)?)?)
}

pub fn scrivi_valori(radice: &Path, valori: &Valori) -> Esito<()> {
    fs::write(file_valori(radice), format!("{}\n", serde_json::to_string_pretty(valori)?))?;
    Ok(())
}

/// Aggiunge i cursori nuovi senza toccare quelli che esistono già.
pub fn unisci_valori(radice: &Path, chiave_pagina: &str, proposti: &[ValoreProposto]) -> Esito<Vec<String>> {
    let mut valori = leggi_valori(radice)?;
    let mut aggiunti = Vec::new();
    {
        let della_pagina = valori.entry(chiave_pagina.to_string()).or_default();
        for p in proposti {
            let Some(valore) = p.valore else { continue };
            if p.chiave.is_empty() || !valore.is_finite() || della_pagina.contains_key(&p.chiave) {
                continue;
            }
            della_pagina.insert(
                p.chiave.clone(),
                Cursore {
                    etichetta: if p.etichetta.is_empty() { p.chiave.clone() } else { p.etichetta.clone() },
                    valore,
                    min: p.min.unwrap_or(0.0),
                    max: p.max.unwrap_or_else(|| (valore * 4.0).max(10.0)),
                    da: p.da.clone(),
                },
            );
            aggiunti.push(p.chiave.clone());
        }
    }
    valori.retain(|_, cursori| !cursori.is_empty());
    if !aggiunti.is_empty() {
        scrivi_valori(radice, &valori)?;
    }
    Ok(aggiunti)
}

// ---------------------------------------------------------------- progetto nuovo

/// Crea un progetto vuoto in una cartella.
pub fn crea_progetto(cartella: &Path, mut config: Config) -> Esito<PathBuf> {
    let radice = assoluto(cartella);
    if radice.join("progetto.json").exists() {
        return Err(Errore(format!("In {} c'è già un progetto.", radice.display())));
    }
    fs::create_dir_all(radice.join("pagine").join(CARTELLA_RELAZIONI))?;
    if config.nome.is_none() {
        config.nome = radice.file_name().map(|n| n.to_string_lossy().into_owned());
    }
    if config.motore.is_none() {
        config.motore = Some("node".to_string());
    }
    if config.agente.is_none() {
        config.agente = Some(ConfigAgente { tipo: Some("claude".to_string()), ..Default::default() });
    }
    fs::write(radice.join("progetto.json"), format!("{}\n", serde_json::to_string_pretty(&config)?))?;
    if !file_valori(&radice).exists() {
        fs::write(file_valori(&radice), "{}\n")?;
    }
    Ok(radice)
}
