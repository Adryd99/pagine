//! Il flusso v2 di Pagine:
//!
//! - **Init (GDD → Roadmap):** importa o scrive il Document Design e genera Milestone e Traguardi.
//! - **Flusso 1 (Chat-First):** parli normalmente in chat → un solo agente coerente lavora sul codice
//!   → il passo di Sync legge il diff reale del codice e aggiorna le Pagine umane, `valori.json` e la Roadmap.
//! - **Flusso 2 (Build da Diff):** modifichi, aggiungi o togli dettagli nelle Pagine a mano
//!   → il motore calcola il diff esatto contro `.pagine/snapshot/` → l'agente riscrive SOLO il codice impattato
//!   → il Sync riallinea eventuali pagine collegate e aggiorna lo snapshot.

use std::fs;
use std::path::{Path, PathBuf};

use crate::agenti::{
    Agente, ModificaProposta, RichiestaAnalisiCodice, RichiestaCodice, RichiestaRoadmap, RichiestaSync, ValoreSync,
};
use crate::build::dir_build_di;
use crate::chat::{
    cancella_pagina, conserva_allegato_pub, differenze_pub, indirizzo_pulito, leggi_storia,
    leggi_testo_pagina, scrivi_storia_pub, scrivi_testo_pagina, Modifica, VoceChat, SCAMBI_RICORDATI,
};
use crate::profili::{nome_gioco_valido, profilo_di};
use crate::progetto::{
    assoluto, carica_progetto, crea_progetto, leggi_config, leggi_valori, scrivi_config, slug, unisci_valori,
    Config, ConfigAgente, ConfigFerro, ValoreProposto,
};
use crate::roadmap::{self, leggi_gdd, leggi_roadmap, salva_gdd, scrivi_roadmap, Roadmap, PAGINA_GDD};
use crate::snapshot::{self, calcola_diff, diff_codice, fotografa_codice, salva_snapshot, DiffProgetto};
use crate::{Errore, Esito};

/// Esito dell'Init / rigenerazione Roadmap dal GDD.
#[derive(Debug, Clone)]
pub struct EsitoInit {
    pub roadmap: Roadmap,
    pub pagine_create: Vec<String>,
}

/// Esito della Build chirurgica a partire dalle modifiche manuali alle pagine.
#[derive(Debug, Clone)]
pub struct EsitoBuildDiff {
    pub diff_applicato: DiffProgetto,
    pub risposta: String,
    pub file_codice: Vec<String>,
    pub pagine_sincronizzate: Vec<Modifica>,
    pub roadmap_aggiornata: Vec<String>,
}

/// Informazioni rilevate automaticamente analizzando la cartella di un progetto di gioco esistente.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RilevamentoCodice {
    pub nome: String,
    pub motore: String,
    pub ferro_radice: Option<String>,
    pub ferro_gioco: Option<String>,
    pub file_trovati: usize,
    pub linguaggio: String,
}

/// Opzioni per preparare l'importazione di un codebase già esistente in Pagine.
#[derive(Debug, Clone)]
pub struct OpzioniImportazione {
    pub dir_codice: PathBuf,
    pub dir_progetto: PathBuf,
    pub motore: String,
    pub ferro: Option<ConfigFerro>,
    pub tipo_agente: String,
    pub gdd: Option<String>,
}

/// Esito dell'estrazione dal codice esistente (reverse-engineering → pagine umane + roadmap).
#[derive(Debug, Clone)]
pub struct EsitoAnalisi {
    pub riepilogo: String,
    pub pagine_estratte: Vec<String>,
    pub valori_estratti: usize,
    pub roadmap: Option<Roadmap>,
}

/// Applica le modifiche alle pagine proposte dal Sync (aggiungi / riscrivi / elimina).
fn applica_modifiche_pagine(radice: &Path, proposte: &[ModificaProposta]) -> Esito<Vec<Modifica>> {
    let mut applicate = Vec::new();
    for m in proposte {
        let testo_nuovo = m.testo.trim();
        let Ok(id) = indirizzo_pulito(&m.pagina) else { continue };
        // Il Sync non sovrascrive mai il GDD senza richiesta esplicita.
        if id == PAGINA_GDD {
            continue;
        }
        let prima = leggi_testo_pagina(radice, &id)?;
        let (azione, aggiunta) = match (m.azione.trim(), &prima) {
            ("elimina", Some(_)) => {
                cancella_pagina(radice, &id)?;
                ("eliminata", "Pagina eliminata.".to_string())
            }
            ("elimina", None) => continue,
            ("riscrivi", Some(p)) if !testo_nuovo.is_empty() => {
                if p.trim() == testo_nuovo {
                    continue;
                }
                scrivi_testo_pagina(radice, &id, testo_nuovo)?;
                ("riscritta", differenze_pub(p, testo_nuovo))
            }
            _ if testo_nuovo.is_empty() => continue,
            (_, Some(p)) => {
                scrivi_testo_pagina(radice, &id, &format!("{}\n{testo_nuovo}", p.trim_end()))?;
                ("aggiornata", testo_nuovo.to_string())
            }
            (_, None) => {
                scrivi_testo_pagina(radice, &id, testo_nuovo)?;
                ("creata", testo_nuovo.to_string())
            }
        };
        applicate.push(Modifica {
            pagina: id.clone(),
            azione: azione.to_string(),
            aggiunta,
            prima,
            dopo: leggi_testo_pagina(radice, &id)?.unwrap_or_default(),
        });
    }
    Ok(applicate)
}

/// Aggiorna `valori.json` con eventuali nuovi cursori esposti durante il Sync.
fn applica_valori_sync(radice: &Path, nuovi: &[ValoreSync]) -> Esito<usize> {
    let mut aggiunti = 0;
    for v in nuovi {
        let Ok(pagina) = indirizzo_pulito(&v.pagina) else { continue };
        let prop = ValoreProposto {
            chiave: v.chiave.clone(),
            etichetta: v.etichetta.clone(),
            valore: v.valore,
            min: v.min,
            max: v.max,
            da: v.da.clone(),
        };
        aggiunti += unisci_valori(radice, &pagina, &[prop])?.len();
    }
    Ok(aggiunti)
}

/// Sincronizza nella cartella di build solo i file dei cursori regolabili (`valori.json` / `valori.rs`),
/// lasciando all'agente piena libertà sui moduli di codice del gioco.
fn sincronizza_valori_build(radice: &Path, dir_build: &Path) -> Esito<()> {
    let progetto = carica_progetto(radice)?;
    let profilo = profilo_di(&progetto.config)?;
    let valori = leggi_valori(&progetto.radice)?;
    let supporto = profilo.supporto(&valori, &[], &progetto.config)?;
    fs::create_dir_all(dir_build)?;
    for (rel, contenuto) in supporto {
        let solo_valori = rel.ends_with("valori.json") || rel.ends_with("_valori.mjs") || rel.ends_with("valori.rs");
        if !solo_valori {
            continue;
        }
        let dest = dir_build.join(&rel);
        // Su un progetto esistente senza cursori non creiamo file extra finché non ci sono valori reali.
        if valori.is_empty() && !dest.exists() && progetto.config.codice.is_some() {
            continue;
        }
        if let Some(p) = dest.parent() {
            fs::create_dir_all(p)?;
        }
        let uguale = fs::read(&dest).map(|c| c == contenuto.as_bytes()).unwrap_or(false);
        if !uguale {
            fs::write(&dest, contenuto.as_bytes())?;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- Init & Roadmap

/// Salva il GDD in `pagine/documenti/gdd.md`, genera la Roadmap e crea le eventuali pagine iniziali.
pub fn init_da_gdd(
    radice: &Path,
    testo_gdd: &str,
    agente: &mut dyn Agente,
) -> Esito<EsitoInit> {
    let radice = assoluto(radice);
    let impronta_gdd = salva_gdd(&radice, testo_gdd)?;
    genera_o_aggiorna_roadmap(&radice, testo_gdd, &impronta_gdd, agente)
}

/// Rigenera (o aggiorna) la Roadmap dal GDD già presente in `pagine/documenti/gdd.md`.
pub fn rigenera_roadmap(radice: &Path, agente: &mut dyn Agente) -> Esito<EsitoInit> {
    let radice = assoluto(radice);
    let testo_gdd = leggi_gdd(&radice)?
        .ok_or_else(|| Errore::nuovo("Manca il Document Design (GDD). Importalo o scrivilo prima di generare la roadmap."))?;
    let impronta_gdd = crate::progetto::impronta(testo_gdd.trim());
    genera_o_aggiorna_roadmap(&radice, &testo_gdd, &impronta_gdd, agente)
}

fn genera_o_aggiorna_roadmap(
    radice: &Path,
    testo_gdd: &str,
    impronta_gdd: &str,
    agente: &mut dyn Agente,
) -> Esito<EsitoInit> {
    let progetto = carica_progetto(radice)?;
    let precedente = leggi_roadmap(radice)?;
    let risposta = agente.genera_roadmap(&RichiestaRoadmap {
        gdd: testo_gdd,
        progetto: &progetto,
        roadmap_precedente: precedente.as_ref(),
    })?;

    let mut pagine_create = Vec::new();
    for init_p in &risposta.pagine_iniziali {
        let Ok(id) = indirizzo_pulito(&init_p.pagina) else { continue };
        if id == PAGINA_GDD || init_p.testo.trim().is_empty() {
            continue;
        }
        if leggi_testo_pagina(radice, &id)?.is_none() {
            scrivi_testo_pagina(radice, &id, init_p.testo.trim())?;
            pagine_create.push(id);
        }
    }

    let roadmap = Roadmap {
        gdd_pagina: PAGINA_GDD.to_string(),
        gdd_impronta: impronta_gdd.to_string(),
        milestone: risposta.milestone,
    };
    scrivi_roadmap(radice, &roadmap)?;

    // Inizializza lo snapshot se non esiste ancora (così le pagine create dall'Init partono pulite o pronte).
    if !snapshot::dir_snapshot(radice).exists() {
        salva_snapshot(radice)?;
    }

    Ok(EsitoInit { roadmap, pagine_create })
}

// ---------------------------------------------------------------- Flusso 1: Chat-First -> Codice -> Sync Pagine & Roadmap

/// Parli normalmente in chat: l'agente lavora direttamente sul codice (con visione completa)
/// e, se il codice è cambiato, il passo di Sync aggiorna automaticamente le Pagine umane,
/// `valori.json`, la Roadmap e lo snapshot.
pub fn chat_sviluppa(
    radice: &Path,
    messaggio: &str,
    pagina_aperta: Option<&str>,
    traguardo_id: Option<&str>,
    allegati: &[PathBuf],
    agente: &mut dyn Agente,
    log: &mut dyn FnMut(&str),
) -> Esito<VoceChat> {
    let progetto = carica_progetto(radice)?;
    let radice = progetto.radice.clone();
    let testo = match messaggio.trim() {
        "" if allegati.is_empty() => return Err(Errore::nuovo("Il messaggio è vuoto.")),
        "" => "Guarda gli allegati.",
        scritto => scritto,
    };

    let mut conservati = Vec::new();
    for origine in allegati {
        conservati.push(conserva_allegato_pub(&radice, origine)?);
    }

    let profilo = profilo_di(&progetto.config)?;
    let dir_build = dir_build_di(&radice, profilo.as_ref(), &progetto.config)?;
    profilo.prepara(&progetto.config, &dir_build, log)?;
    sincronizza_valori_build(&radice, &dir_build)?;

    let gdd = leggi_gdd(&radice)?;
    let rm = leggi_roadmap(&radice)?;
    let traguardo = traguardo_id.and_then(|id| rm.as_ref().and_then(|r| r.traguardo(id)).cloned());
    let diff_manuale = calcola_diff(&radice)?;
    let diff_testo = (!diff_manuale.vuoto()).then(|| diff_manuale.come_testo());

    let mut storia = leggi_storia(&radice)?;
    let da = storia.len().saturating_sub(SCAMBI_RICORDATI);
    let valori = leggi_valori(&radice)?;

    let foto_prima = fotografa_codice(&dir_build)?;
    log("L'agente sta lavorando sul codice…");

    let esito_codice = agente.lavora_su_codice(&RichiestaCodice {
        richiesta: testo,
        da_diff: false,
        diff_pagine: diff_testo.as_deref(),
        progetto: &progetto,
        valori: &valori,
        gdd: gdd.as_deref(),
        roadmap: rm.as_ref(),
        traguardo: traguardo.as_ref(),
        pagina_aperta,
        storia: &storia[da..],
        allegati: &conservati,
        profilo: profilo.as_ref(),
        config: &progetto.config,
        dir_build: &dir_build,
    })?;

    let foto_dopo = fotografa_codice(&dir_build)?;
    let (file_codice, diff_del_codice) = diff_codice(&foto_prima, &foto_dopo);

    let mut modifiche_pagine = Vec::new();
    let mut aggiornamenti_roadmap = Vec::new();

    // Applica subito eventuali nuovi cursori dichiarati direttamente dall'agente codice.
    let mut valori_aggiunti = applica_valori_sync(&radice, &esito_codice.valori)?;
    if valori_aggiunti > 0 {
        let _ = sincronizza_valori_build(&radice, &dir_build);
    }

    // Se il codice è cambiato (o sono nati nuovi valori regolabili), sincronizza lo Specchio Vivente!
    if !file_codice.is_empty() || !esito_codice.riepilogo_codice.trim().is_empty() || valori_aggiunti > 0 {
        log("Sincronizzo le pagine descrittive e la roadmap…");
        let progetto_ora = carica_progetto(&radice)?;
        let valori_ora = leggi_valori(&radice)?;
        let sync = agente.sincronizza_spec(&RichiestaSync {
            richiesta_utente: testo,
            risposta_codice: &esito_codice.risposta,
            diff_codice: &diff_del_codice,
            file_toccati: &file_codice,
            progetto: &progetto_ora,
            valori: &valori_ora,
            roadmap: rm.as_ref(),
            traguardo: traguardo.as_ref(),
        })?;

        modifiche_pagine = applica_modifiche_pagine(&radice, &sync.modifiche)?;
        let da_sync = applica_valori_sync(&radice, &sync.valori)?;
        valori_aggiunti += da_sync;
        if da_sync > 0 {
            let _ = sincronizza_valori_build(&radice, &dir_build);
        }
        aggiornamenti_roadmap = roadmap::applica_aggiornamenti(&radice, &sync.roadmap)?;
        salva_snapshot(&radice)?;
    }
    let _ = valori_aggiunti;

    let voce = VoceChat {
        id: format!("m{}", storia.len() + 1),
        messaggio: testo.to_string(),
        risposta: esito_codice.risposta.trim().to_string(),
        domande: Vec::new(),
        modifiche: modifiche_pagine,
        annullato: false,
        pagina: None,
        allegati: conservati
            .iter()
            .map(|p| p.strip_prefix(&radice).unwrap_or(p).to_string_lossy().replace('\\', "/"))
            .collect(),
        girate: Vec::new(),
        file_codice,
        aggiornamenti_roadmap,
        traguardo: traguardo.map(|t| t.titolo),
    };
    storia.push(voce.clone());
    scrivi_storia_pub(&radice, &storia)?;
    Ok(voce)
}

// ---------------------------------------------------------------- Flusso 2: Edit Pagine -> Diff -> Build Chirurgica

/// Applica al codice SOLO le modifiche manuali fatte dall'utente nelle Pagine (aggiunte, modifiche, rimozioni),
/// poi sincronizza eventuali pagine collegate, aggiorna la Roadmap e salva il nuovo snapshot.
pub fn applica_diff_pagine(
    radice: &Path,
    agente: &mut dyn Agente,
    log: &mut dyn FnMut(&str),
) -> Esito<EsitoBuildDiff> {
    let progetto = carica_progetto(radice)?;
    let radice = progetto.radice.clone();
    let diff = calcola_diff(&radice)?;

    if diff.vuoto() {
        return Ok(EsitoBuildDiff {
            diff_applicato: diff,
            risposta: "Pagine e codice sono già sincronizzati: nessuna modifica da applicare.".to_string(),
            file_codice: Vec::new(),
            pagine_sincronizzate: Vec::new(),
            roadmap_aggiornata: Vec::new(),
        });
    }

    let profilo = profilo_di(&progetto.config)?;
    let dir_build = dir_build_di(&radice, profilo.as_ref(), &progetto.config)?;
    profilo.prepara(&progetto.config, &dir_build, log)?;
    sincronizza_valori_build(&radice, &dir_build)?;

    let gdd = leggi_gdd(&radice)?;
    let rm = leggi_roadmap(&radice)?;
    let valori = leggi_valori(&radice)?;
    let diff_testo = diff.come_testo();

    let foto_prima = fotografa_codice(&dir_build)?;
    log(&format!("Applico {} modifiche manuali al codice…", diff.voci.len()));

    let esito_codice = agente.lavora_su_codice(&RichiestaCodice {
        richiesta: "Applica al codice le modifiche fatte manualmente alle pagine.",
        da_diff: true,
        diff_pagine: Some(&diff_testo),
        progetto: &progetto,
        valori: &valori,
        gdd: gdd.as_deref(),
        roadmap: rm.as_ref(),
        traguardo: None,
        pagina_aperta: None,
        storia: &[],
        allegati: &[],
        profilo: profilo.as_ref(),
        config: &progetto.config,
        dir_build: &dir_build,
    })?;

    let foto_dopo = fotografa_codice(&dir_build)?;
    let (file_codice, diff_del_codice) = diff_codice(&foto_prima, &foto_dopo);

    let valori_diretti = applica_valori_sync(&radice, &esito_codice.valori)?;
    if valori_diretti > 0 {
        let _ = sincronizza_valori_build(&radice, &dir_build);
    }

    if file_codice.is_empty() && esito_codice.risposta.trim().is_empty() && valori_diretti == 0 {
        return Err(Errore::nuovo(
            "L'agente non ha prodotto modifiche né risposte: lo snapshot non è stato aggiornato così puoi riprovare.",
        ));
    }

    log("Riallineo eventuali pagine collegate e la roadmap…");
    let progetto_ora = carica_progetto(&radice)?;
    let valori_ora = leggi_valori(&radice)?;
    let sync = agente.sincronizza_spec(&RichiestaSync {
        richiesta_utente: &format!("Applica al codice le modifiche manuali alle pagine:\n{diff_testo}"),
        risposta_codice: &esito_codice.risposta,
        diff_codice: &diff_del_codice,
        file_toccati: &file_codice,
        progetto: &progetto_ora,
        valori: &valori_ora,
        roadmap: rm.as_ref(),
        traguardo: None,
    })?;

    let pagine_sincronizzate = applica_modifiche_pagine(&radice, &sync.modifiche)?;
    if applica_valori_sync(&radice, &sync.valori)? > 0 {
        let _ = sincronizza_valori_build(&radice, &dir_build);
    }
    let roadmap_aggiornata = roadmap::applica_aggiornamenti(&radice, &sync.roadmap)?;

    // Ora pagine e codice tornano perfettamente allineati!
    salva_snapshot(&radice)?;

    // Annota anche nella chat così resta traccia leggibile di ciò che la build ha applicato.
    let mut storia = leggi_storia(&radice)?;
    let elenco_pagine: Vec<String> = diff.voci.iter().map(|v| format!("{} ({})", v.id, v.azione.nome())).collect();
    storia.push(VoceChat {
        id: format!("m{}", storia.len() + 1),
        messaggio: format!("Build da modifiche manuali: {}", elenco_pagine.join(", ")),
        risposta: esito_codice.risposta.trim().to_string(),
        domande: Vec::new(),
        modifiche: pagine_sincronizzate.clone(),
        annullato: false,
        pagina: None,
        allegati: Vec::new(),
        girate: Vec::new(),
        file_codice: file_codice.clone(),
        aggiornamenti_roadmap: roadmap_aggiornata.clone(),
        traguardo: None,
    });
    let _ = scrivi_storia_pub(&radice, &storia);

    Ok(EsitoBuildDiff {
        diff_applicato: diff,
        risposta: esito_codice.risposta,
        file_codice,
        pagine_sincronizzate,
        roadmap_aggiornata,
    })
}

/// Quando una pagina viene modificata o eliminata a mano, segna eventuali traguardi completati come `DaRiallineare`.
pub fn notifica_modifica_manuale(radice: &Path, id_pagina: &str) -> Esito<()> {
    let _ = roadmap::segna_da_riallineare(radice, &[id_pagina.to_string()])?;
    Ok(())
}

/// Ritorna tutti i file presenti nella cartella di build (per la vista Codice).
pub fn elenco_file_codice(radice: &Path) -> Esito<(PathBuf, Vec<String>)> {
    let progetto = carica_progetto(radice)?;
    let profilo = profilo_di(&progetto.config)?;
    let dir = dir_build_di(&progetto.radice, profilo.as_ref(), &progetto.config)?;
    let foto = fotografa_codice(&dir)?;
    Ok((dir, foto.into_keys().collect()))
}

/// Inizializza la chat con una bozza di prompt guidato per progettare il GDD insieme all'AI.
pub fn prompt_gdd_guidato(nome_progetto: &str) -> String {
    format!(
        "Voglio progettare insieme il Game Design Document (GDD) di \"{nome_progetto}\". Fammi 4-5 domande essenziali (genere, loop principale, stile, sistemi chiave, scope della prima versione giocabile) così poi lo scriviamo in documenti/gdd."
    )
}

// ---------------------------------------------------------------- Importazione progetto esistente & Reverse-Engineering

/// Analizza in modo deterministico una cartella di codice esistente per riconoscere engine (es. Ferro),
/// linguaggio e numero di file sorgenti.
pub fn rileva_progetto_esistente(dir_codice: &Path) -> Esito<RilevamentoCodice> {
    let dir_codice = assoluto(dir_codice);
    if !dir_codice.is_dir() {
        return Err(Errore(format!("La cartella non esiste: {}", dir_codice.display())));
    }
    let nome = dir_codice
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "gioco".to_string());

    let foto = fotografa_codice(&dir_codice)?;
    let file_trovati = foto.len();

    // 1. Rilevamento diretto di un gioco Ferro in `<radice_ferro>/games/<gioco>`
    let padre_e_games = dir_codice
        .parent()
        .and_then(|p| p.file_name())
        .map(|n| n.eq_ignore_ascii_case("games"))
        .unwrap_or(false);
    if padre_e_games {
        if let Some(radice_ferro) = dir_codice.parent().and_then(|p| p.parent()) {
            if radice_ferro.join("crates").join("ferro_app").exists() {
                let mut gioco = slug(&nome);
                if !nome_gioco_valido(&gioco) {
                    gioco = format!("gioco_{gioco}").trim_end_matches('_').to_string();
                }
                return Ok(RilevamentoCodice {
                    nome,
                    motore: "ferro".to_string(),
                    ferro_radice: Some(radice_ferro.to_string_lossy().replace('\\', "/")),
                    ferro_gioco: Some(gioco),
                    file_trovati,
                    linguaggio: "Ferro (Rust)".to_string(),
                });
            }
        }
    }

    // 2. Rilevamento linguaggio / framework per progetti standalone
    let cargo_toml = dir_codice.join("Cargo.toml");
    if cargo_toml.is_file() {
        let testo_cargo = fs::read_to_string(&cargo_toml).unwrap_or_default();
        let ferro_radice = testo_cargo.lines().find_map(|riga| {
            if !riga.contains("ferro_app") {
                return None;
            }
            let dopo = riga.split("path").nth(1)?.split('"').nth(1)?;
            let p = Path::new(dopo);
            let risolto = if p.is_absolute() { p.to_path_buf() } else { dir_codice.join(p) };
            // `.../crates/ferro_app` -> radice dell'engine Ferro
            risolto.parent().and_then(|c| c.parent()).filter(|r| r.join("crates/ferro_app").exists()).map(|r| {
                r.to_string_lossy().replace('\\', "/")
            })
        });
        let linguaggio = if testo_cargo.contains("ferro_app") || ferro_radice.is_some() {
            "Ferro (Rust)".to_string()
        } else {
            "Rust".to_string()
        };
        return Ok(RilevamentoCodice {
            nome,
            motore: "codice".to_string(),
            ferro_radice,
            ferro_gioco: None,
            file_trovati,
            linguaggio,
        });
    }

    let ha_ts = foto.keys().any(|k| k.ends_with(".ts") || k.ends_with(".tsx"));
    let ha_js = foto.keys().any(|k| k.ends_with(".js") || k.ends_with(".mjs") || k.ends_with(".jsx"));
    if dir_codice.join("package.json").is_file() || ha_js || ha_ts {
        return Ok(RilevamentoCodice {
            nome,
            motore: if ha_ts { "codice".to_string() } else { "node".to_string() },
            ferro_radice: None,
            ferro_gioco: None,
            file_trovati,
            linguaggio: if ha_ts { "TypeScript / JS".to_string() } else { "JavaScript (Node.js)".to_string() },
        });
    }

    let linguaggio = if dir_codice.join("project.godot").is_file() || foto.keys().any(|k| k.ends_with(".gd")) {
        "Godot (GDScript)"
    } else if foto.keys().any(|k| k.ends_with(".cs")) {
        "C# (Unity / Godot)"
    } else if foto.keys().any(|k| k.ends_with(".cpp") || k.ends_with(".hpp") || k.ends_with(".c")) {
        "C / C++"
    } else if foto.keys().any(|k| k.ends_with(".py")) {
        "Python"
    } else {
        "Codice generico"
    };

    Ok(RilevamentoCodice {
        nome,
        motore: "codice".to_string(),
        ferro_radice: None,
        ferro_gioco: None,
        file_trovati,
        linguaggio: linguaggio.to_string(),
    })
}

/// Crea (o aggiorna) `progetto.json`, `pagine/` e l'eventuale GDD per collegare Pagine a un progetto esistente.
pub fn prepara_importazione(opzioni: &OpzioniImportazione) -> Esito<PathBuf> {
    let dir_codice = assoluto(&opzioni.dir_codice);
    let dir_progetto = assoluto(&opzioni.dir_progetto);
    if !dir_codice.is_dir() {
        return Err(Errore(format!("La cartella del codice non esiste: {}", dir_codice.display())));
    }

    let nome_default = dir_codice
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "gioco".to_string());

    // Determina se serve scrivere `config.codice` esplicito.
    let codice_esplicito = if opzioni.motore == "ferro" {
        // Se coincide già con `<ferro.radice>/games/<ferro.gioco>`, non serve duplicare `codice`.
        let standard = opzioni
            .ferro
            .as_ref()
            .map(|f| assoluto(&PathBuf::from(&f.radice).join("games").join(&f.gioco)))
            .map(|p| p == dir_codice)
            .unwrap_or(false);
        if standard {
            None
        } else if dir_progetto == dir_codice {
            Some(".".to_string())
        } else {
            Some(dir_codice.to_string_lossy().replace('\\', "/"))
        }
    } else if dir_progetto == dir_codice {
        Some(".".to_string())
    } else {
        Some(dir_codice.to_string_lossy().replace('\\', "/"))
    };

    let radice = if dir_progetto.join("progetto.json").exists() {
        let mut cfg = leggi_config(&dir_progetto)?;
        if cfg.nome.is_none() {
            cfg.nome = Some(nome_default);
        }
        cfg.motore = Some(opzioni.motore.clone());
        cfg.ferro = opzioni.ferro.clone();
        cfg.codice = codice_esplicito;
        let ag = cfg.agente.get_or_insert_with(ConfigAgente::default);
        ag.tipo = Some(opzioni.tipo_agente.clone());
        scrivi_config(&dir_progetto, &cfg)?;
        fs::create_dir_all(dir_progetto.join("pagine"))?;
        dir_progetto
    } else {
        let cfg = Config {
            nome: Some(nome_default),
            motore: Some(opzioni.motore.clone()),
            agente: Some(ConfigAgente { tipo: Some(opzioni.tipo_agente.clone()), ..Default::default() }),
            ferro: opzioni.ferro.clone(),
            codice: codice_esplicito,
            ..Default::default()
        };
        crea_progetto(&dir_progetto, cfg)?
    };

    if let Some(gdd) = opzioni.gdd.as_deref().map(str::trim).filter(|g| !g.is_empty()) {
        salva_gdd(&radice, gdd)?;
    }

    Ok(radice)
}

/// Costruisce un albero compatto dei file del codice e un'anteprima iniziale (entro ~14 KB)
/// per l'agente di analisi.
fn prepara_contesto_codice(foto: &std::collections::BTreeMap<String, String>) -> (String, String) {
    let mut albero = Vec::new();
    for (percorso, contenuto) in foto.iter().take(300) {
        let righe = contenuto.lines().count();
        albero.push(format!("- {percorso} ({righe} righe)"));
    }
    if foto.len() > 300 {
        albero.push(format!("... (+ altri {} file)", foto.len() - 300));
    }

    // Ordina dando priorità a manifest e sorgenti (`src/`, `.rs`, `.gd`, `.cs`, `.ts`, `.mjs`, `.js`).
    let mut ordinati: Vec<(&String, &String)> = foto.iter().collect();
    ordinati.sort_by_key(|(k, _)| {
        let priorita = if k.ends_with("Cargo.toml") || k.ends_with("package.json") || k.ends_with("README.md") {
            0
        } else if k.starts_with("src/") {
            1
        } else if k.ends_with(".rs") || k.ends_with(".mjs") || k.ends_with(".ts") || k.ends_with(".gd") || k.ends_with(".cs") {
            2
        } else {
            3
        };
        (priorita, k.as_str())
    });

    let mut anteprima = String::new();
    const LIMITE_ANTEPRIMA: usize = 14_000;
    for (percorso, contenuto) in ordinati {
        if anteprima.len() >= LIMITE_ANTEPRIMA {
            break;
        }
        let estratto: String = contenuto.lines().take(55).collect::<Vec<_>>().join("\n");
        let blocco = format!("### {percorso}\n{estratto}\n\n");
        if anteprima.len() + blocco.len() > LIMITE_ANTEPRIMA && !anteprima.is_empty() {
            break;
        }
        anteprima.push_str(&blocco);
    }

    (albero.join("\n"), anteprima)
}

/// Analizza il codebase esistente (in sola lettura) insieme all'eventuale GDD ed estrae:
/// - le pagine descrittive in linguaggio naturale organizzate per domini/argomenti
/// - i valori/cursori chiave rilevati nel codice
/// - la Roadmap con stato di avanzamento reale (completato / in_corso / da_fare)
/// - lo snapshot iniziale così pagine e codice partono subito sincronizzati!
pub fn estrai_da_codice(
    radice: &Path,
    agente: &mut dyn Agente,
    log: &mut dyn FnMut(&str),
) -> Esito<EsitoAnalisi> {
    let radice = assoluto(radice);
    let progetto = carica_progetto(&radice)?;
    let profilo = profilo_di(&progetto.config)?;
    let dir_build = dir_build_di(&radice, profilo.as_ref(), &progetto.config)?;

    if !dir_build.exists() {
        return Err(Errore(format!(
            "Non trovo la cartella del codice ({}). Controlla le impostazioni del progetto.",
            dir_build.display()
        )));
    }

    log("Scansiono i file del progetto esistente…");
    let foto = fotografa_codice(&dir_build)?;
    if foto.is_empty() {
        return Err(Errore(format!(
            "Non ho trovato file sorgenti leggibili in {}.",
            dir_build.display()
        )));
    }

    let (albero_codice, anteprima_codice) = prepara_contesto_codice(&foto);
    let gdd = leggi_gdd(&radice)?;
    let precedente = leggi_roadmap(&radice)?;

    log(&format!("Analizzo {} file con {} ed estraggo struttura e descrizioni…", foto.len(), agente.nome()));
    let risposta = agente.analizza_codice(&RichiestaAnalisiCodice {
        progetto: &progetto,
        gdd: gdd.as_deref(),
        roadmap_precedente: precedente.as_ref(),
        profilo: profilo.as_ref(),
        config: &progetto.config,
        dir_build: &dir_build,
        albero_codice: &albero_codice,
        anteprima_codice: &anteprima_codice,
    })?;

    log("Scrivo le pagine in linguaggio umano e aggiorno la roadmap…");
    let mut pagine_estratte = Vec::new();
    let mut modifiche_chat = Vec::new();
    for voce in &risposta.pagine {
        let Ok(id) = indirizzo_pulito(&voce.pagina) else { continue };
        let testo = voce.testo.trim();
        if id == PAGINA_GDD || testo.is_empty() {
            continue;
        }
        let prima = leggi_testo_pagina(&radice, &id)?;
        scrivi_testo_pagina(&radice, &id, testo)?;
        let azione = if prima.is_some() { "riscritta" } else { "creata" };
        modifiche_chat.push(Modifica {
            pagina: id.clone(),
            azione: azione.to_string(),
            aggiunta: testo.lines().next().unwrap_or(testo).to_string(),
            prima,
            dopo: testo.to_string(),
        });
        pagine_estratte.push(id);
    }

    let valori_estratti = applica_valori_sync(&radice, &risposta.valori)?;

    let roadmap = if !risposta.milestone.is_empty() {
        let impronta_gdd = gdd
            .as_deref()
            .map(|g| crate::progetto::impronta(g.trim()))
            .unwrap_or_default();
        let rm = Roadmap {
            gdd_pagina: PAGINA_GDD.to_string(),
            gdd_impronta: impronta_gdd,
            milestone: risposta.milestone,
        };
        scrivi_roadmap(&radice, &rm)?;
        Some(rm)
    } else {
        leggi_roadmap(&radice)?
    };

    // Snapshot iniziale: da questo momento le pagine estratte e il codice esistente sono allineati!
    salva_snapshot(&radice)?;

    // Annota nella chat il risultato dell'importazione.
    let mut storia = leggi_storia(&radice)?;
    let riepilogo = if risposta.riepilogo.trim().is_empty() {
        format!(
            "Analisi completata: estratte {} pagine dal codice esistente ({} file analizzati).",
            pagine_estratte.len(),
            foto.len()
        )
    } else {
        risposta.riepilogo.trim().to_string()
    };
    storia.push(VoceChat {
        id: format!("m{}", storia.len() + 1),
        messaggio: format!("Importazione ed estrazione dal codice esistente ({} file)", foto.len()),
        risposta: riepilogo.clone(),
        domande: Vec::new(),
        modifiche: modifiche_chat,
        annullato: false,
        pagina: None,
        allegati: Vec::new(),
        girate: Vec::new(),
        file_codice: Vec::new(),
        aggiornamenti_roadmap: roadmap
            .as_ref()
            .map(|r| {
                let (fatti, tot) = r.avanzamento();
                vec![format!("Avanzamento rilevato: {fatti}/{tot}")]
            })
            .unwrap_or_default(),
        traguardo: None,
    });
    let _ = scrivi_storia_pub(&radice, &storia);

    Ok(EsitoAnalisi { riepilogo, pagine_estratte, valori_estratti, roadmap })
}
