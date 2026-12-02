//! Il motore delle pagine.
//!
//! Una persona descrive il software a parole, in pagine organizzate per dominio.
//! Il motore fa leggere ogni pagina a un agente, fa scrivere il codice e i controlli,
//! e ricostruisce solo ciò che è cambiato.

pub mod agenti;
pub mod asset;
pub mod blocco;
pub mod build;
pub mod bvh;
pub mod chat;
pub mod esporta;
pub mod flusso;
pub mod guida;
pub mod profili;
pub mod progetto;
pub mod prompt;
pub mod roadmap;
pub mod snapshot;

use std::fmt;

/// Un errore del motore: sempre una frase che si può mostrare alla persona.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Errore(pub String);

impl Errore {
    pub fn nuovo(messaggio: impl Into<String>) -> Self {
        Errore(messaggio.into())
    }
}

impl fmt::Display for Errore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Errore {}

impl From<std::io::Error> for Errore {
    fn from(e: std::io::Error) -> Self {
        Errore(format!("Problema con un file: {e}"))
    }
}

impl From<serde_json::Error> for Errore {
    fn from(e: serde_json::Error) -> Self {
        Errore(format!("Un file non è scritto nel formato atteso: {e}"))
    }
}

pub type Esito<T> = Result<T, Errore>;
