//! Roadmap e Init da GDD (Game Design Document).
//!
//! La roadmap vive in `.pagine/roadmap.json`: nasce dall'Init (GDD importato o scritto in chat)
//! e avanza automaticamente a ogni passo di Sync dopo che l'agente modifica il codice.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::blocco::dir_interna;
use crate::chat;
use crate::progetto::{assoluto, carica_progetto, imposta_documento, impronta};
use crate::{Errore, Esito};

/// L'indirizzo standard del Game Design Document dentro `pagine/`.
pub const PAGINA_GDD: &str = "documenti/gdd";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StatoTraguardo {
    #[default]
    DaFare,
    InCorso,
    Completato,
    DaRiallineare,
    Rimandato,
}

impl StatoTraguardo {
    pub fn nome(self) -> &'static str {
        match self {
            StatoTraguardo::DaFare => "da fare",
            StatoTraguardo::InCorso => "in corso",
            StatoTraguardo::Completato => "completato",
            StatoTraguardo::DaRiallineare => "da riallineare",
            StatoTraguardo::Rimandato => "rimandato",
        }
    }

    pub fn da_testo(s: &str) -> Self {
        match s.trim().to_lowercase().as_str() {
            "in_corso" | "in corso" => StatoTraguardo::InCorso,
            "completato" | "fatto" | "done" | "completed" => StatoTraguardo::Completato,
            "da_riallineare" | "da riallineare" => StatoTraguardo::DaRiallineare,
            "rimandato" | "sospeso" | "deferred" => StatoTraguardo::Rimandato,
            _ => StatoTraguardo::DaFare,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Traguardo {
    pub id: String,
    pub titolo: String,
    #[serde(default)]
    pub descrizione: String,
    #[serde(default)]
    pub stato: StatoTraguardo,
    /// Le pagine umane collegate a questo traguardo (es. `armi/pugnale`).
    #[serde(default)]
    pub pagine: Vec<String>,
    /// True se aggiunto in corso d'opera fuori dal GDD iniziale.
    #[serde(default)]
    pub extra: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Milestone {
    pub id: String,
    pub titolo: String,
    #[serde(default)]
    pub descrizione: String,
    #[serde(default)]
    pub traguardi: Vec<Traguardo>,
}

impl Milestone {
    /// `(completati, totali_attivi)` — i traguardi rimandati non sporcano la percentuale.
    pub fn avanzamento(&self) -> (usize, usize) {
        let attivi: Vec<&Traguardo> = self.traguardi.iter().filter(|t| t.stato != StatoTraguardo::Rimandato).collect();
        let fatti = attivi.iter().filter(|t| t.stato == StatoTraguardo::Completato).count();
        (fatti, attivi.len())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Roadmap {
    /// Indirizzo della pagina del GDD (di solito `documenti/gdd`).
    #[serde(default)]
    pub gdd_pagina: String,
    /// Impronta del testo del GDD quando la roadmap è stata generata.
    #[serde(default)]
    pub gdd_impronta: String,
    #[serde(default)]
    pub milestone: Vec<Milestone>,
}

impl Roadmap {
    /// Avanzamento complessivo `(completati, totali_attivi)`.
    pub fn avanzamento(&self) -> (usize, usize) {
        let mut fatti = 0;
        let mut totali = 0;
        for m in &self.milestone {
            let (f, t) = m.avanzamento();
            fatti += f;
            totali += t;
        }
        (fatti, totali)
    }

    pub fn frazione(&self) -> f32 {
        let (fatti, totali) = self.avanzamento();
        if totali == 0 {
            0.0
        } else {
            fatti as f32 / totali as f32
        }
    }

    pub fn traguardo(&self, id: &str) -> Option<&Traguardo> {
        self.milestone.iter().flat_map(|m| m.traguardi.iter()).find(|t| t.id == id)
    }

    pub fn traguardo_mut(&mut self, id: &str) -> Option<&mut Traguardo> {
        self.milestone.iter_mut().flat_map(|m| m.traguardi.iter_mut()).find(|t| t.id == id)
    }

    /// Il prossimo traguardo da fare o in corso, per il pulsante «Lavora sul prossimo passo».
    pub fn prossimo(&self) -> Option<&Traguardo> {
        self.milestone
            .iter()
            .flat_map(|m| m.traguardi.iter())
            .find(|t| matches!(t.stato, StatoTraguardo::InCorso | StatoTraguardo::DaRiallineare | StatoTraguardo::DaFare))
    }

    /// Testo sintetico della roadmap da dare come contesto agli agenti.
    pub fn riassunto_testo(&self) -> String {
        if self.milestone.is_empty() {
            return "Nessuna roadmap definita.".to_string();
        }
        let mut righe = Vec::new();
        for m in &self.milestone {
            let (f, t) = m.avanzamento();
            righe.push(format!("### {} ({}/{})", m.titolo, f, t));
            for tr in &m.traguardi {
                let pagine = if tr.pagine.is_empty() {
                    String::new()
                } else {
                    format!(" [pagine: {}]", tr.pagine.join(", "))
                };
                righe.push(format!("- [{}] {} ({}): {}{}", tr.stato.nome(), tr.id, tr.titolo, tr.descrizione, pagine));
            }
        }
        righe.join("\n")
    }
}

/// Un aggiornamento alla roadmap proposto dal passo di Sync dopo una modifica al codice.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AggiornamentoRoadmap {
    /// ID di un traguardo esistente, oppure vuoto se è un traguardo extra nato in chat.
    #[serde(default)]
    pub id: String,
    /// `da_fare`, `in_corso`, `completato`, `da_riallineare`, `rimandato`.
    #[serde(default)]
    pub stato: String,
    /// Usato solo se `id` non esiste ancora: titolo del nuovo traguardo extra.
    #[serde(default)]
    pub titolo: String,
    #[serde(default)]
    pub descrizione: String,
    #[serde(default)]
    pub pagine: Vec<String>,
}

fn file_roadmap(radice: &Path) -> PathBuf {
    dir_interna(radice).join("roadmap.json")
}

pub fn leggi_roadmap(radice: &Path) -> Esito<Option<Roadmap>> {
    let file = file_roadmap(&assoluto(radice));
    if !file.exists() {
        return Ok(None);
    }
    Ok(Some(serde_json::from_str(&fs::read_to_string(file)?)?))
}

pub fn scrivi_roadmap(radice: &Path, roadmap: &Roadmap) -> Esito<()> {
    let radice = assoluto(radice);
    fs::create_dir_all(dir_interna(&radice))?;
    fs::write(file_roadmap(&radice), format!("{}\n", serde_json::to_string_pretty(roadmap)?))?;
    Ok(())
}

/// Salva il GDD in `pagine/documenti/gdd.md` e lo marca come documento.
pub fn salva_gdd(radice: &Path, testo: &str) -> Esito<String> {
    let radice = assoluto(radice);
    if testo.trim().is_empty() {
        return Err(Errore::nuovo("Il documento di design (GDD) è vuoto."));
    }
    chat::scrivi_testo_pagina(&radice, PAGINA_GDD, testo)?;
    imposta_documento(&radice, PAGINA_GDD, true)?;
    Ok(impronta(testo.trim()))
}

/// Legge il testo del GDD se esiste in `pagine/documenti/gdd.md` (o nella pagina registrata nella roadmap).
pub fn leggi_gdd(radice: &Path) -> Esito<Option<String>> {
    let radice = assoluto(radice);
    let id = leggi_roadmap(&radice)?.map(|r| r.gdd_pagina).filter(|s| !s.is_empty()).unwrap_or_else(|| PAGINA_GDD.to_string());
    chat::leggi_testo_pagina(&radice, &id)
}

/// Cambia manualmente lo stato di un traguardo (per esempio: Rimandato / Da fare / Completato).
pub fn imposta_stato_traguardo(radice: &Path, id_traguardo: &str, stato: StatoTraguardo) -> Esito<Roadmap> {
    let radice = assoluto(radice);
    let mut roadmap = leggi_roadmap(&radice)?
        .ok_or_else(|| Errore::nuovo("Questo progetto non ha ancora una roadmap."))?;
    let Some(t) = roadmap.traguardo_mut(id_traguardo) else {
        return Err(Errore(format!("Non trovo il traguardo \"{id_traguardo}\".")));
    };
    t.stato = stato;
    scrivi_roadmap(&radice, &roadmap)?;
    Ok(roadmap)
}

/// Segna come `DaRiallineare` i traguardi completati che dipendono da pagine modificate a mano.
pub fn segna_da_riallineare(radice: &Path, pagine_toccate: &[String]) -> Esito<usize> {
    if pagine_toccate.is_empty() {
        return Ok(0);
    }
    let radice = assoluto(radice);
    let Some(mut roadmap) = leggi_roadmap(&radice)? else {
        return Ok(0);
    };
    let mut segnati = 0;
    for m in &mut roadmap.milestone {
        for t in &mut m.traguardi {
            if t.stato == StatoTraguardo::Completato && t.pagine.iter().any(|p| pagine_toccate.contains(p)) {
                t.stato = StatoTraguardo::DaRiallineare;
                segnati += 1;
            }
        }
    }
    if segnati > 0 {
        scrivi_roadmap(&radice, &roadmap)?;
    }
    Ok(segnati)
}

/// Applica gli aggiornamenti alla roadmap restituiti dal Sync. Restituisce i titoli aggiornati.
pub fn applica_aggiornamenti(radice: &Path, aggiornamenti: &[AggiornamentoRoadmap]) -> Esito<Vec<String>> {
    if aggiornamenti.is_empty() {
        return Ok(Vec::new());
    }
    let radice = assoluto(radice);
    let Some(mut roadmap) = leggi_roadmap(&radice)? else {
        return Ok(Vec::new());
    };
    let mut toccati = Vec::new();
    for agg in aggiornamenti {
        let nuovo_stato = StatoTraguardo::da_testo(&agg.stato);
        if !agg.id.is_empty() {
            if let Some(t) = roadmap.traguardo_mut(&agg.id) {
                t.stato = nuovo_stato;
                for p in &agg.pagine {
                    if let Ok(pulito) = chat::indirizzo_pulito(p) {
                        if !t.pagine.contains(&pulito) {
                            t.pagine.push(pulito);
                        }
                    }
                }
                toccati.push(format!("{} → {}", t.titolo, t.stato.nome()));
                continue;
            }
        }
        // Traguardo extra nato in chat fuori dal GDD iniziale.
        if !agg.titolo.trim().is_empty() {
            let extra_id = if agg.id.is_empty() {
                format!("extra-{}", toccati.len() + 1)
            } else {
                agg.id.clone()
            };
            let pagine: Vec<String> = agg.pagine.iter().filter_map(|p| chat::indirizzo_pulito(p).ok()).collect();
            let extra_ms = match roadmap.milestone.iter_mut().find(|m| m.id == "extra") {
                Some(m) => m,
                None => {
                    roadmap.milestone.push(Milestone {
                        id: "extra".to_string(),
                        titolo: "Aggiunti in corso d'opera".to_string(),
                        descrizione: "Funzionalità nate in chat fuori dal GDD iniziale.".to_string(),
                        traguardi: Vec::new(),
                    });
                    roadmap.milestone.last_mut().unwrap()
                }
            };
            extra_ms.traguardi.push(Traguardo {
                id: extra_id,
                titolo: agg.titolo.trim().to_string(),
                descrizione: agg.descrizione.trim().to_string(),
                stato: nuovo_stato,
                pagine,
                extra: true,
            });
            toccati.push(format!("+ {} ({})", agg.titolo.trim(), nuovo_stato.nome()));
        }
    }
    if !toccati.is_empty() {
        // Aggiorna l'impronta del GDD se presente.
        if let Ok(prog) = carica_progetto(&radice) {
            if let Some(p) = prog.pagine.iter().find(|p| p.id == roadmap.gdd_pagina) {
                roadmap.gdd_impronta = p.impronta_testo.clone();
            }
        }
        scrivi_roadmap(&radice, &roadmap)?;
    }
    Ok(toccati)
}
