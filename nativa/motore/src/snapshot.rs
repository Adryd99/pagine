//! Snapshot e diff deterministico delle pagine umane.
//!
//! `.pagine/snapshot/` conserva la copia delle pagine all'ultimo momento in cui
//! pagine e codice erano sincronizzati. Quando la persona modifica, aggiunge o elimina
//! delle pagine a mano, il motore calcola in Rust il diff esatto — senza chiedere a un LLM.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::blocco::dir_interna;
use crate::progetto::{assoluto, carica_progetto};
use crate::Esito;

pub fn dir_snapshot(radice: &Path) -> PathBuf {
    dir_interna(radice).join("snapshot")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AzioneDiff {
    Aggiunta,
    Modificata,
    Rimossa,
}

impl AzioneDiff {
    pub fn nome(self) -> &'static str {
        match self {
            AzioneDiff::Aggiunta => "aggiunta",
            AzioneDiff::Modificata => "modificata",
            AzioneDiff::Rimossa => "rimossa",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffPagina {
    pub id: String,
    pub azione: AzioneDiff,
    pub documento: bool,
    pub prima: String,
    pub dopo: String,
    /// Righe tolte (`−`) e aggiunte (`+`), pronte per la UI e per il prompt dell'agente.
    pub righe: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DiffProgetto {
    pub voci: Vec<DiffPagina>,
    /// True se `.pagine/snapshot/` esiste già; false su un progetto mai sincronizzato.
    pub inizializzato: bool,
}

impl DiffProgetto {
    pub fn vuoto(&self) -> bool {
        self.voci.is_empty()
    }

    /// Solo le modifiche che impattano il codice (esclude i documenti, tranne se l'utente li vuole).
    pub fn operative(&self) -> Vec<&DiffPagina> {
        self.voci.iter().filter(|v| !v.documento).collect()
    }

    pub fn voce(&self, id: &str) -> Option<&DiffPagina> {
        self.voci.iter().find(|v| v.id == id)
    }

    /// Testo compatto e chiarissimo del diff da passare all'agente di build.
    pub fn come_testo(&self) -> String {
        if self.voci.is_empty() {
            return "Nessuna modifica nelle pagine.".to_string();
        }
        self.voci
            .iter()
            .map(|v| {
                let etichetta = if v.documento { " (documento)" } else { "" };
                let corpo = if v.righe.is_empty() {
                    match v.azione {
                        AzioneDiff::Aggiunta => v.dopo.clone(),
                        AzioneDiff::Rimossa => "(pagina eliminata)".to_string(),
                        AzioneDiff::Modificata => v.dopo.clone(),
                    }
                } else {
                    v.righe.clone()
                };
                format!("### [{}] {}{}\n{}", v.azione.nome().to_uppercase(), v.id, etichetta, corpo)
            })
            .collect::<Vec<_>>()
            .join("\n\n")
    }
}

fn normalizza(testo: &str) -> String {
    testo.replace("\r\n", "\n").trim().to_string()
}

/// Differenza riga per riga tra due testi: prima le righe sparite (`−`), poi quelle nuove (`+`).
pub fn diff_righe(prima: &str, dopo: &str) -> String {
    let pulite = |t: &str| -> Vec<String> {
        t.lines().map(str::trim).filter(|r| !r.is_empty()).map(str::to_string).collect()
    };
    let (vecchie, nuove) = (pulite(prima), pulite(dopo));
    let mut esito: Vec<String> = Vec::new();
    for r in &vecchie {
        if !nuove.contains(r) {
            esito.push(format!("− {r}"));
        }
    }
    for r in &nuove {
        if !vecchie.contains(r) {
            esito.push(format!("+ {r}"));
        }
    }
    esito.join("\n")
}

fn leggi_albero_md(cartella: &Path, base: &Path, mappa: &mut BTreeMap<String, String>) -> Esito<()> {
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
            leggi_albero_md(&percorso, base, mappa)?;
        } else if nome.to_lowercase().ends_with(".md") {
            let rel = percorso.strip_prefix(base).unwrap_or(&percorso).to_string_lossy().replace('\\', "/");
            let id = rel[..rel.len() - 3].to_string();
            let testo = normalizza(&fs::read_to_string(&percorso)?);
            mappa.insert(id, testo);
        }
    }
    Ok(())
}

/// Confronta le pagine attuali in `pagine/` con l'ultimo snapshot salvato in `.pagine/snapshot/`.
pub fn calcola_diff(radice: &Path) -> Esito<DiffProgetto> {
    let radice = assoluto(radice);
    let progetto = carica_progetto(&radice)?;
    let dir_snap = dir_snapshot(&radice);
    let inizializzato = dir_snap.exists();

    let mut attuali = BTreeMap::new();
    leggi_albero_md(&radice.join("pagine"), &radice.join("pagine"), &mut attuali)?;

    let mut precedenti = BTreeMap::new();
    if inizializzato {
        leggi_albero_md(&dir_snap, &dir_snap, &mut precedenti)?;
    }

    let mut tutti_id = BTreeSet::new();
    for id in attuali.keys().chain(precedenti.keys()) {
        tutti_id.insert(id.clone());
    }

    let mut voci = Vec::new();
    for id in tutti_id {
        let documento = progetto.config.documenti.contains(&id);
        match (precedenti.get(&id), attuali.get(&id)) {
            (None, Some(dopo)) => {
                let righe = diff_righe("", dopo);
                voci.push(DiffPagina {
                    id,
                    azione: AzioneDiff::Aggiunta,
                    documento,
                    prima: String::new(),
                    dopo: dopo.clone(),
                    righe,
                });
            }
            (Some(prima), None) => {
                let righe = diff_righe(prima, "");
                voci.push(DiffPagina {
                    id,
                    azione: AzioneDiff::Rimossa,
                    documento,
                    prima: prima.clone(),
                    dopo: String::new(),
                    righe,
                });
            }
            (Some(prima), Some(dopo)) if prima != dopo => {
                let righe = diff_righe(prima, dopo);
                voci.push(DiffPagina {
                    id,
                    azione: AzioneDiff::Modificata,
                    documento,
                    prima: prima.clone(),
                    dopo: dopo.clone(),
                    righe,
                });
            }
            _ => {}
        }
    }

    Ok(DiffProgetto { voci, inizializzato })
}

/// Salva una copia esatta di tutte le pagine attuali in `.pagine/snapshot/`.
/// Da chiamare quando pagine e codice sono allineati (dopo Init, dopo Chat+Sync, dopo Build da diff).
pub fn salva_snapshot(radice: &Path) -> Esito<()> {
    let radice = assoluto(radice);
    let dir_snap = dir_snapshot(&radice);
    if dir_snap.exists() {
        fs::remove_dir_all(&dir_snap)?;
    }
    fs::create_dir_all(&dir_snap)?;

    let mut attuali = BTreeMap::new();
    leggi_albero_md(&radice.join("pagine"), &radice.join("pagine"), &mut attuali)?;

    for (id, testo) in attuali {
        let dest = dir_snap.join(format!("{id}.md"));
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(dest, format!("{testo}\n"))?;
    }
    Ok(())
}

/// Fotografia dei file testuali/sorgenti nella cartella di build, per ricavare il diff del codice prodotto.
pub fn fotografa_codice(dir_build: &Path) -> Esito<BTreeMap<String, String>> {
    let mut mappa = BTreeMap::new();
    fotografa_codice_in(dir_build, dir_build, &mut mappa)?;
    Ok(mappa)
}

fn fotografa_codice_in(dir: &Path, base: &Path, mappa: &mut BTreeMap<String, String>) -> Esito<()> {
    if !dir.exists() {
        return Ok(());
    }
    let radice = dir == base;
    for voce in fs::read_dir(dir)? {
        let voce = voce?;
        let nome = voce.file_name().to_string_lossy().into_owned();
        if nome.starts_with('.') || matches!(nome.as_str(), "target" | "node_modules" | "dist") {
            continue;
        }
        // Quando Pagine vive nella stessa cartella del codebase importato, ignora i metadati di Pagine.
        if radice && matches!(nome.as_str(), "pagine" | "progetto.json" | "valori.json" | "asset.json") {
            continue;
        }
        if matches!(nome.as_str(), "Cargo.lock" | "package-lock.json" | "pnpm-lock.yaml" | "yarn.lock") {
            continue;
        }
        let percorso = voce.path();
        if percorso.is_dir() {
            fotografa_codice_in(&percorso, base, mappa)?;
        } else if percorso.is_file() {
            // Limitiamo la lettura a file testuali ragionevoli (< 256 KB).
            if let Ok(meta) = fs::metadata(&percorso) {
                if meta.len() > 256 * 1024 {
                    continue;
                }
            }
            if let Ok(testo) = fs::read_to_string(&percorso) {
                let rel = percorso.strip_prefix(base).unwrap_or(&percorso).to_string_lossy().replace('\\', "/");
                mappa.insert(rel, testo);
            }
        }
    }
    Ok(())
}

/// Sintetizza in testo compatto cosa è cambiato nel codice tra due fotografie della cartella di build.
pub fn diff_codice(prima: &BTreeMap<String, String>, dopo: &BTreeMap<String, String>) -> (Vec<String>, String) {
    let mut toccati = Vec::new();
    let mut blocchi = Vec::new();
    let mut tutti = BTreeSet::new();
    for k in prima.keys().chain(dopo.keys()) {
        tutti.insert(k.clone());
    }
    for file in tutti {
        // Ignora i file di supporto generati automaticamente (es. valori.rs) nel riepilogo semantico.
        if file.ends_with("valori.rs") || file.ends_with("valori.json") || file.ends_with("_valori.mjs") {
            continue;
        }
        match (prima.get(&file), dopo.get(&file)) {
            (None, Some(nuovo)) => {
                toccati.push(file.clone());
                let anteprima: String = nuovo.lines().take(60).collect::<Vec<_>>().join("\n");
                blocchi.push(format!("### CREATO: {file}\n{anteprima}"));
            }
            (Some(_), None) => {
                toccati.push(file.clone());
                blocchi.push(format!("### RIMOSSO: {file}"));
            }
            (Some(vecchio), Some(nuovo)) if vecchio != nuovo => {
                toccati.push(file.clone());
                let d = diff_righe(vecchio, nuovo);
                let breve: String = d.lines().take(60).collect::<Vec<_>>().join("\n");
                blocchi.push(format!("### MODIFICATO: {file}\n{breve}"));
            }
            _ => {}
        }
    }
    (toccati, blocchi.join("\n\n"))
}
