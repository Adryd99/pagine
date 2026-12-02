//! La guida del coordinatore. Prima di costruire le pagine, un agente legge tutto il progetto
//! (pagine, documenti, relazioni) e scrive una guida comune: come le parti stanno insieme,
//! come si chiamano le cose che si scambiano. Ogni agente che scrive il codice di una pagina la riceve.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::blocco::dir_interna;
use crate::progetto::{impronta, Progetto};
use crate::Esito;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Guida {
    /// L'impronta di tutto il progetto nel momento in cui la guida è stata scritta.
    #[serde(default)]
    pub impronta: String,
    #[serde(default)]
    pub testo: String,
}

fn file_guida(radice: &Path) -> PathBuf {
    dir_interna(radice).join("guida.json")
}

pub fn leggi_guida(radice: &Path) -> Esito<Option<Guida>> {
    let file = file_guida(radice);
    if !file.exists() {
        return Ok(None);
    }
    Ok(Some(serde_json::from_str(&fs::read_to_string(file)?)?))
}

pub fn scrivi_guida(radice: &Path, guida: &Guida) -> Esito<()> {
    fs::create_dir_all(dir_interna(radice))?;
    fs::write(file_guida(radice), format!("{}\n", serde_json::to_string_pretty(guida)?))?;
    Ok(())
}

/// Cambia quando cambia qualunque cosa scritta nel progetto: una pagina, un documento, una relazione.
pub fn impronta_progetto(progetto: &Progetto) -> String {
    let mut tutto = String::new();
    for p in &progetto.pagine {
        tutto.push_str(&format!("{}|{}|{}\n", p.id, p.documento, p.impronta_testo));
    }
    for r in &progetto.relazioni {
        tutto.push_str(&format!("{}|{}\n", r.id, impronta(&r.testo)));
    }
    impronta(&tutto)
}

/// La guida, solo se vale ancora per il progetto com'è adesso.
pub fn guida_attuale(progetto: &Progetto) -> Esito<Option<Guida>> {
    Ok(leggi_guida(&progetto.radice)?.filter(|g| g.impronta == impronta_progetto(progetto)))
}
