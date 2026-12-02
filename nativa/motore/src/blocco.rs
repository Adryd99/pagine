//! Il blocco ricorda, per ogni pagina, da quale testo è stato costruito il codice
//! e quali file ha prodotto. È ciò che permette di ricostruire solo ciò che cambia.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::progetto::{Pagina, Progetto};
use crate::Esito;

/// L'indirizzo, riservato, del lavoro finale del coordinatore: mettere insieme il gioco intero.
/// Nel blocco sta accanto alle pagine, ma non è una pagina scritta dalla persona.
pub const ID_INSIEME: &str = "coordinatore/insieme";

pub fn dir_interna(radice: &Path) -> PathBuf {
    radice.join(".pagine")
}

fn file_blocco(radice: &Path) -> PathBuf {
    dir_interna(radice).join("blocco.json")
}

fn file_riepilogo(radice: &Path, id: &str) -> PathBuf {
    dir_interna(radice).join("riepiloghi").join(format!("{id}.json"))
}

/// Ciò che il motore ricorda di una pagina costruita.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Voce {
    /// L'impronta della pagina al momento dell'ultima build riuscita; manca se non è mai riuscita.
    #[serde(default)]
    pub impronta: Option<String>,
    #[serde(default)]
    pub impronta_testo: String,
    /// Il nome del modulo: resta quello della prima build, anche se la pagina viene spostata.
    #[serde(default)]
    pub modulo: Option<String>,
    #[serde(default)]
    pub file: Vec<String>,
    #[serde(default)]
    pub controllo: Option<String>,
    #[serde(default)]
    pub tentativi: u32,
    #[serde(default)]
    pub provata: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nota: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub errore: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dettaglio: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Blocco {
    #[serde(default)]
    pub pagine: BTreeMap<String, Voce>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Parti {
    #[serde(default)]
    pub aspetto: String,
    #[serde(default)]
    pub carattere: String,
}

/// Il riepilogo «ho capito che» di una pagina.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Riepilogo {
    /// La chiave dei cursori: resta quella della prima volta, anche se la pagina viene spostata.
    #[serde(default)]
    pub chiave: String,
    #[serde(default)]
    pub impronta_testo: String,
    #[serde(default)]
    pub punti: Vec<String>,
    #[serde(default)]
    pub domande: Vec<String>,
    #[serde(default)]
    pub parti: Parti,
    #[serde(default)]
    pub confermato: bool,
}

pub fn leggi_blocco(radice: &Path) -> Esito<Blocco> {
    let file = file_blocco(radice);
    if !file.exists() {
        return Ok(Blocco::default());
    }
    Ok(serde_json::from_str(&fs::read_to_string(file)?)?)
}

pub fn scrivi_blocco(radice: &Path, blocco: &Blocco) -> Esito<()> {
    fs::create_dir_all(dir_interna(radice))?;
    fs::write(file_blocco(radice), format!("{}\n", serde_json::to_string_pretty(blocco)?))?;
    Ok(())
}

pub fn leggi_riepilogo(radice: &Path, id: &str) -> Esito<Option<Riepilogo>> {
    let file = file_riepilogo(radice, id);
    if !file.exists() {
        return Ok(None);
    }
    Ok(Some(serde_json::from_str(&fs::read_to_string(file)?)?))
}

pub fn scrivi_riepilogo(radice: &Path, id: &str, riepilogo: &Riepilogo) -> Esito<()> {
    let file = file_riepilogo(radice, id);
    if let Some(cartella) = file.parent() {
        fs::create_dir_all(cartella)?;
    }
    fs::write(file, format!("{}\n", serde_json::to_string_pretty(riepilogo)?))?;
    Ok(())
}

/// Se una pagina è stata spostata o rinominata senza cambiarne il testo,
/// il blocco la segue: spostare una pagina non deve ricostruire nulla.
/// Restituisce gli spostamenti riconosciuti, come coppie (da, a).
pub fn allinea_spostamenti(progetto: &Progetto, blocco: &mut Blocco) -> Esito<Vec<(String, String)>> {
    let orfane: Vec<String> =
        blocco.pagine.keys().filter(|id| *id != ID_INSIEME && !progetto.pagine.iter().any(|p| &p.id == *id)).cloned().collect();
    let mut spostamenti = Vec::new();
    for vecchio in orfane {
        let impronta_testo = blocco.pagine[&vecchio].impronta_testo.clone();
        let nuova = progetto
            .pagine
            .iter()
            .find(|p| !blocco.pagine.contains_key(&p.id) && p.impronta_testo == impronta_testo)
            .map(|p| p.id.clone());
        let Some(nuova) = nuova else { continue };
        if let Some(voce) = blocco.pagine.remove(&vecchio) {
            blocco.pagine.insert(nuova.clone(), voce);
        }
        let da = file_riepilogo(&progetto.radice, &vecchio);
        if da.exists() {
            let a = file_riepilogo(&progetto.radice, &nuova);
            if let Some(cartella) = a.parent() {
                fs::create_dir_all(cartella)?;
            }
            fs::rename(da, a)?;
        }
        spostamenti.push((vecchio, nuova));
    }
    Ok(spostamenti)
}

/// Pagine che il blocco conosce ma che non vanno più costruite: cancellate, oppure diventate documenti.
pub fn pagine_rimosse(progetto: &Progetto, blocco: &Blocco) -> Vec<String> {
    blocco
        .pagine
        .keys()
        .filter(|id| *id != ID_INSIEME && !progetto.pagine.iter().any(|p| &p.id == *id && !p.documento))
        .cloned()
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Stato {
    Scritta,
    Costruita,
    Provata,
    DaRivedere,
    /// Una pagina che si legge ma non diventa codice.
    Documento,
}

impl Stato {
    pub fn nome(self) -> &'static str {
        match self {
            Stato::Scritta => "scritta",
            Stato::Costruita => "costruita",
            Stato::Provata => "provata",
            Stato::DaRivedere => "da rivedere",
            Stato::Documento => "documento",
        }
    }

    pub const TUTTI: [Stato; 4] = [Stato::Scritta, Stato::Costruita, Stato::Provata, Stato::DaRivedere];
}

/// Lo stato di una pagina e, quando serve, il motivo a parole.
pub fn stato_pagina(pagina: &Pagina, blocco: &Blocco) -> (Stato, String) {
    if pagina.documento {
        return (Stato::Documento, "si legge, non diventa codice".to_string());
    }
    let Some(voce) = blocco.pagine.get(&pagina.id) else {
        return (Stato::Scritta, "il codice non esiste ancora".to_string());
    };
    if let Some(errore) = &voce.errore {
        return (Stato::DaRivedere, errore.clone());
    }
    if voce.impronta.as_deref() != Some(pagina.impronta.as_str()) {
        let motivo = if voce.impronta_testo != pagina.impronta_testo {
            "il testo è cambiato dall'ultima build"
        } else {
            "una relazione del suo dominio è cambiata dall'ultima build"
        };
        return (Stato::DaRivedere, motivo.to_string());
    }
    if voce.provata {
        return (Stato::Provata, String::new());
    }
    (Stato::Costruita, voce.nota.clone().unwrap_or_default())
}

/// Gli indirizzi delle pagine che la prossima build deve ricostruire.
pub fn piano(progetto: &Progetto, blocco: &Blocco) -> Vec<String> {
    progetto
        .pagine
        .iter()
        .filter(|p| matches!(stato_pagina(p, blocco).0, Stato::Scritta | Stato::DaRivedere))
        .map(|p| p.id.clone())
        .collect()
}
