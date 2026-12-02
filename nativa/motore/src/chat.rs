//! La chat. Ogni pagina ha la sua: si parla con il responsabile di quella pagina, che conosce
//! il testo, la build e il codice. La chat generale è quella del coordinatore, che vede tutto
//! e gira le domande alla pagina responsabile. Chi risponde può anche scrivere nelle pagine
//! ciò che la persona decide; ogni scrittura si può annullare.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::agenti::{Agente, ContestoChat, RichiestaArchivia, SchedaPagina};
use crate::blocco::{dir_interna, leggi_blocco, leggi_riepilogo, stato_pagina};
use crate::build::dir_build_di;
use crate::guida::leggi_guida;
use crate::profili::{coda, profilo_di};
use crate::progetto::{assoluto, carica_progetto, Progetto};
use crate::{Errore, Esito};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Modifica {
    pub pagina: String,
    /// `creata`, `aggiornata`, `riscritta` oppure `eliminata`.
    pub azione: String,
    pub aggiunta: String,
    /// Il testo della pagina prima del messaggio; manca se la pagina non esisteva.
    pub prima: Option<String>,
    pub dopo: String,
}

/// Una domanda che il coordinatore ha girato a una pagina, con la risposta ricevuta.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Girata {
    pub pagina: String,
    pub domanda: String,
    pub risposta: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct VoceChat {
    pub id: String,
    pub messaggio: String,
    pub risposta: String,
    #[serde(default)]
    pub domande: Vec<String>,
    #[serde(default)]
    pub modifiche: Vec<Modifica>,
    #[serde(default)]
    pub annullato: bool,
    /// La pagina a cui appartiene la conversazione; manca per la chat generale.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pagina: Option<String>,
    /// I file allegati al messaggio, come percorsi dentro il progetto.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allegati: Vec<String>,
    /// Le domande girate dal coordinatore alle pagine responsabili, con le loro risposte.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub girate: Vec<Girata>,
    /// File di codice creati o modificati durante questo scambio (flusso Chat-First).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub file_codice: Vec<String>,
    /// Traguardi della roadmap avanzati o aggiunti durante questo scambio.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aggiornamenti_roadmap: Vec<String>,
    /// Traguardo della roadmap su cui si stava lavorando, se indicato.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub traguardo: Option<String>,
}

/// La cartella del progetto in cui finiscono gli allegati della chat.
pub const CARTELLA_ALLEGATI: &str = "allegati";

/// I messaggi di una conversazione: quella di una pagina, oppure quella generale.
/// Ogni pagina ha la sua chat, così non si mescolano discorsi diversi.
pub fn storia_di<'a>(storia: &'a [VoceChat], argomento: Option<&str>) -> Vec<&'a VoceChat> {
    storia.iter().filter(|v| v.pagina.as_deref() == argomento).collect()
}

/// Copia un allegato dentro il progetto e restituisce dove è finito.
/// Se esiste già un file diverso con lo stesso nome, il nuovo prende un numero.
fn conserva_allegato(radice: &Path, origine: &Path) -> Esito<PathBuf> {
    if !origine.is_file() {
        return Err(Errore(format!("Non trovo il file da allegare: {}", origine.display())));
    }
    let cartella = radice.join(CARTELLA_ALLEGATI);
    fs::create_dir_all(&cartella)?;
    if origine.parent() == Some(cartella.as_path()) {
        return Ok(origine.to_path_buf());
    }
    let contenuto = fs::read(origine)?;
    let nome = origine.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "allegato".to_string());
    let (radice_nome, estensione) = match nome.rsplit_once('.') {
        Some((r, e)) if !r.is_empty() => (r.to_string(), format!(".{e}")),
        _ => (nome.clone(), String::new()),
    };
    let mut numero = 1;
    loop {
        let candidato = if numero == 1 { nome.clone() } else { format!("{radice_nome}-{numero}{estensione}") };
        let destinazione = cartella.join(&candidato);
        if !destinazione.exists() {
            fs::write(&destinazione, &contenuto)?;
            return Ok(destinazione);
        }
        if fs::read(&destinazione)? == contenuto {
            return Ok(destinazione);
        }
        numero += 1;
    }
}

fn file_storia(radice: &Path) -> PathBuf {
    dir_interna(radice).join("chat.json")
}

pub fn leggi_storia(radice: &Path) -> Esito<Vec<VoceChat>> {
    let file = file_storia(&assoluto(radice));
    if !file.exists() {
        return Ok(Vec::new());
    }
    Ok(serde_json::from_str(&fs::read_to_string(file)?)?)
}

pub fn scrivi_storia_pub(radice: &Path, storia: &[VoceChat]) -> Esito<()> {
    scrivi_storia(radice, storia)
}

pub fn conserva_allegato_pub(radice: &Path, origine: &Path) -> Esito<PathBuf> {
    conserva_allegato(radice, origine)
}

pub fn differenze_pub(prima: &str, dopo: &str) -> String {
    differenze(prima, dopo)
}

fn scrivi_storia(radice: &Path, storia: &[VoceChat]) -> Esito<()> {
    fs::create_dir_all(dir_interna(radice))?;
    fs::write(file_storia(radice), format!("{}\n", serde_json::to_string_pretty(storia)?))?;
    Ok(())
}

fn senza_accento(c: char) -> char {
    match c {
        'à' | 'á' | 'â' | 'ä' => 'a',
        'è' | 'é' | 'ê' | 'ë' => 'e',
        'ì' | 'í' | 'î' | 'ï' => 'i',
        'ò' | 'ó' | 'ô' | 'ö' => 'o',
        'ù' | 'ú' | 'û' | 'ü' => 'u',
        altro => altro,
    }
}

/// Un indirizzo di pagina sicuro: solo cartelle e nomi semplici, dentro `pagine`.
pub fn indirizzo_pulito(grezzo: &str) -> Esito<String> {
    let senza_estensione = grezzo.trim().trim_end_matches(".md").replace('\\', "/");
    let mut parti = Vec::new();
    for parte in senza_estensione.split('/') {
        let mut pulita = String::new();
        let mut trattino = false;
        for c in parte.trim().to_lowercase().chars().map(senza_accento) {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                if trattino && !pulita.is_empty() {
                    pulita.push('-');
                }
                trattino = false;
                pulita.push(c);
            } else {
                trattino = true;
            }
        }
        let pulita = pulita.trim_matches('-').to_string();
        if !pulita.is_empty() {
            parti.push(pulita);
        }
    }
    if parti.is_empty() {
        return Err(Errore(format!("Indirizzo di pagina non valido: \"{grezzo}\".")));
    }
    Ok(parti.join("/"))
}

fn file_pagina(radice: &Path, id: &str) -> PathBuf {
    radice.join("pagine").join(format!("{id}.md"))
}

pub fn leggi_testo_pagina(radice: &Path, id: &str) -> Esito<Option<String>> {
    let file = file_pagina(radice, id);
    if !file.exists() {
        return Ok(None);
    }
    Ok(Some(fs::read_to_string(file)?.replace("\r\n", "\n")))
}

pub fn scrivi_testo_pagina(radice: &Path, id: &str, testo: &str) -> Esito<()> {
    if testo.trim().is_empty() {
        return Err(Errore::nuovo("La pagina non può essere vuota."));
    }
    let file = file_pagina(radice, id);
    if let Some(cartella) = file.parent() {
        fs::create_dir_all(cartella)?;
    }
    fs::write(file, format!("{}\n", testo.replace("\r\n", "\n").trim_end()))?;
    Ok(())
}

pub fn cancella_pagina(radice: &Path, id: &str) -> Esito<()> {
    let file = file_pagina(radice, id);
    if file.exists() {
        fs::remove_file(file)?;
    }
    Ok(())
}

/// Il titolo sotto cui finiscono, in una pagina, le risposte alle domande dell'agente.
pub const TITOLO_CHIARIMENTI: &str = "Chiarimenti:";

/// Scrive in fondo alla pagina le risposte della persona alle domande dell'agente.
/// Ogni risposta resta accanto alla sua domanda, così chi rilegge la pagina capisce di cosa si parla.
/// Le risposte vuote vengono saltate. Restituisce quante ne ha scritte.
pub fn rispondi_alle_domande(radice: &Path, id: &str, risposte: &[(String, String)]) -> Esito<usize> {
    let radice = assoluto(radice);
    let Some(testo) = leggi_testo_pagina(&radice, id)? else {
        return Err(Errore(format!("Non trovo la pagina \"{id}\".")));
    };
    let valide: Vec<(&str, &str)> = risposte
        .iter()
        .map(|(domanda, risposta)| (domanda.trim(), risposta.trim()))
        .filter(|(domanda, risposta)| !domanda.is_empty() && !risposta.is_empty())
        .collect();
    if valide.is_empty() {
        return Ok(0);
    }
    let mut nuovo = testo.trim_end().to_string();
    if !nuovo.lines().any(|riga| riga.trim() == TITOLO_CHIARIMENTI) {
        nuovo.push_str(&format!("\n\n{TITOLO_CHIARIMENTI}"));
    }
    for (domanda, risposta) in &valide {
        nuovo.push_str(&format!("\n- {domanda} {risposta}"));
    }
    scrivi_testo_pagina(&radice, id, &nuovo)?;
    Ok(valide.len())
}

/// Qualcosa che la persona ha tolto o cambiato nelle pagine dopo l'ultima build.
/// Alla build successiva il coordinatore ripulisce il codice di tutto il progetto.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Ritocco {
    /// Il messaggio della chat da cui nasce: serve per toglierlo se viene annullato.
    pub id: String,
    pub cosa: String,
    pub pagine: Vec<String>,
}

fn file_ritocchi(radice: &Path) -> PathBuf {
    dir_interna(radice).join("ritocchi.json")
}

pub fn leggi_ritocchi(radice: &Path) -> Esito<Vec<Ritocco>> {
    let file = file_ritocchi(&assoluto(radice));
    if !file.exists() {
        return Ok(Vec::new());
    }
    Ok(serde_json::from_str(&fs::read_to_string(file)?)?)
}

pub fn scrivi_ritocchi(radice: &Path, ritocchi: &[Ritocco]) -> Esito<()> {
    fs::create_dir_all(dir_interna(radice))?;
    fs::write(file_ritocchi(radice), format!("{}\n", serde_json::to_string_pretty(ritocchi)?))?;
    Ok(())
}

/// Cosa è cambiato tra due testi, riga per riga: prima ciò che è sparito, poi ciò che è nuovo.
fn differenze(prima: &str, dopo: &str) -> String {
    let righe = |t: &str| t.lines().map(str::trim).filter(|r| !r.is_empty()).map(str::to_string).collect::<Vec<_>>();
    let (vecchie, nuove) = (righe(prima), righe(dopo));
    let mut esito: Vec<String> = vecchie.iter().filter(|r| !nuove.contains(r)).map(|r| format!("− {r}")).collect();
    esito.extend(nuove.iter().filter(|r| !vecchie.contains(r)).map(|r| format!("+ {r}")));
    esito.join("\n")
}

/// A quante pagine il coordinatore può girare una domanda in un solo messaggio.
pub const GIRATE_MASSIME: usize = 3;

/// Ciò che serve a chi risponde: lo stato delle pagine, dov'è il codice, la guida.
fn contesto_chat(progetto: &Progetto, pagina: Option<&str>, girata: bool) -> Esito<ContestoChat> {
    let radice = &progetto.radice;
    let blocco = leggi_blocco(radice)?;
    let a_parole = |p: &crate::progetto::Pagina| {
        let (stato, motivo) = stato_pagina(p, &blocco);
        if motivo.is_empty() {
            stato.nome().to_string()
        } else {
            format!("{} ({motivo})", stato.nome())
        }
    };
    // Se il motore di gioco non è a posto (per esempio manca l'engine) si risponde lo stesso, senza codice.
    let (dir_build, cartelle_extra) = match profilo_di(&progetto.config) {
        Ok(profilo) => (
            dir_build_di(radice, profilo.as_ref(), &progetto.config).ok().filter(|d| d.is_dir()),
            profilo.permessi_agente(&progetto.config).map(|p| p.cartelle_extra).unwrap_or_default(),
        ),
        Err(_) => (None, Vec::new()),
    };
    let scheda = match pagina.and_then(|id| progetto.pagine.iter().find(|p| p.id == id)) {
        Some(p) => {
            let voce = blocco.pagine.get(&p.id);
            let riepilogo = leggi_riepilogo(radice, &p.id)?.filter(|r| r.impronta_testo == p.impronta_testo);
            Some(SchedaPagina {
                stato: a_parole(p),
                modulo: voce.and_then(|v| v.modulo.clone()),
                file: voce.map(|v| v.file.clone()).unwrap_or_default(),
                controllo: voce.and_then(|v| v.controllo.clone()),
                punti: riepilogo.as_ref().map(|r| r.punti.clone()).unwrap_or_default(),
                domande: riepilogo.map(|r| r.domande).unwrap_or_default(),
                errore: voce.and_then(|v| v.dettaglio.as_ref()).map(|d| coda(d, 1500)),
            })
        }
        None => None,
    };
    let stati = if pagina.is_none() { progetto.pagine.iter().map(|p| (p.id.clone(), a_parole(p))).collect() } else { Vec::new() };
    Ok(ContestoChat { dir_build, cartelle_extra, scheda, stati, guida: leggi_guida(radice)?.map(|g| g.testo), girata })
}

/// Quanti scambi precedenti vede l'agente: abbastanza per seguire il discorso,
/// senza far crescere ogni richiesta con tutta la storia.
pub const SCAMBI_RICORDATI: usize = 8;

/// Manda un messaggio in chat. Con una pagina aperta risponde il responsabile di quella pagina;
/// senza, risponde il coordinatore, che può girare la domanda alle pagine responsabili.
/// Chi risponde vede gli ultimi scambi della sua conversazione, lo stato della build e il codice.
/// Se la persona ha deciso qualcosa, viene scritto nelle pagine: il risultato dice cosa, pagina per pagina.
pub fn archivia(
    radice: &Path,
    messaggio: &str,
    agente: &mut dyn Agente,
    pagina_aperta: Option<&str>,
    allegati: &[PathBuf],
) -> Esito<VoceChat> {
    let progetto = carica_progetto(radice)?;
    let radice = progetto.radice.clone();
    let testo = match messaggio.trim() {
        "" if allegati.is_empty() => return Err(Errore::nuovo("Il messaggio è vuoto.")),
        "" => "Guarda gli allegati.",
        scritto => scritto,
    };

    // Gli allegati vengono copiati nel progetto: così restano anche se l'originale sparisce.
    let mut conservati = Vec::new();
    for origine in allegati {
        conservati.push(conserva_allegato(&radice, origine)?);
    }

    // L'agente vede solo la conversazione di questa pagina (o quella generale).
    let mut storia = leggi_storia(&radice)?;
    let filo: Vec<VoceChat> = storia_di(&storia, pagina_aperta).into_iter().cloned().collect();
    let da = filo.len().saturating_sub(SCAMBI_RICORDATI);
    let risposta = agente.archivia(&RichiestaArchivia {
        messaggio: testo,
        progetto: &progetto,
        storia: &filo[da..],
        pagina_aperta,
        allegati: &conservati,
        contesto: contesto_chat(&progetto, pagina_aperta, false)?,
    })?;

    // Il coordinatore gira le domande: ogni pagina responsabile risponde con ciò che sa di sé.
    let mut girate: Vec<Girata> = Vec::new();
    if pagina_aperta.is_none() {
        for inoltro in risposta.inoltra.iter().take(GIRATE_MASSIME) {
            let domanda = inoltro.domanda.trim();
            let Ok(id) = indirizzo_pulito(&inoltro.pagina) else { continue };
            if domanda.is_empty() || girate.iter().any(|g| g.pagina == id) {
                continue;
            }
            if !progetto.pagine.iter().any(|p| p.id == id) {
                girate.push(Girata {
                    pagina: id.clone(),
                    domanda: domanda.to_string(),
                    risposta: "Questa pagina non esiste: non c'è nessuno a cui chiedere.".to_string(),
                });
                continue;
            }
            let filo_pagina: Vec<VoceChat> = storia_di(&storia, Some(&id)).into_iter().cloned().collect();
            let da = filo_pagina.len().saturating_sub(SCAMBI_RICORDATI);
            let dalla_pagina = agente.archivia(&RichiestaArchivia {
                messaggio: domanda,
                progetto: &progetto,
                storia: &filo_pagina[da..],
                pagina_aperta: Some(&id),
                allegati: &[],
                contesto: contesto_chat(&progetto, Some(&id), true)?,
            })?;
            girate.push(Girata { pagina: id, domanda: domanda.to_string(), risposta: dalla_pagina.risposta.trim().to_string() });
        }
    }

    let mut modifiche = Vec::new();
    for m in &risposta.modifiche {
        let testo_nuovo = m.testo.trim();
        let id = indirizzo_pulito(&m.pagina)?;
        let prima = leggi_testo_pagina(&radice, &id)?;
        let (azione, aggiunta) = match (m.azione.trim(), &prima) {
            // Eliminare: la pagina sparisce. Il suo codice lo toglie la prossima build.
            ("elimina", Some(_)) => {
                cancella_pagina(&radice, &id)?;
                ("eliminata", "Pagina eliminata.".to_string())
            }
            ("elimina", None) => continue,
            // Riscrivere: il testo nuovo prende il posto di quello vecchio, così ciò che è stato tolto non lascia traccia.
            ("riscrivi", Some(p)) if !testo_nuovo.is_empty() => {
                if p.trim() == testo_nuovo {
                    continue;
                }
                scrivi_testo_pagina(&radice, &id, testo_nuovo)?;
                ("riscritta", differenze(p, testo_nuovo))
            }
            _ if testo_nuovo.is_empty() => continue,
            (_, Some(p)) => {
                scrivi_testo_pagina(&radice, &id, &format!("{}\n{testo_nuovo}", p.trim_end()))?;
                ("aggiornata", testo_nuovo.to_string())
            }
            (_, None) => {
                scrivi_testo_pagina(&radice, &id, testo_nuovo)?;
                ("creata", testo_nuovo.to_string())
            }
        };
        modifiche.push(Modifica {
            pagina: id.clone(),
            azione: azione.to_string(),
            aggiunta,
            prima,
            dopo: leggi_testo_pagina(&radice, &id)?.unwrap_or_default(),
        });
    }

    let voce = VoceChat {
        id: format!("m{}", storia.len() + 1),
        messaggio: testo.to_string(),
        risposta: risposta.risposta.trim().to_string(),
        domande: risposta.domande,
        modifiche,
        annullato: false,
        pagina: pagina_aperta.map(str::to_string),
        allegati: conservati
            .iter()
            .map(|p| p.strip_prefix(&radice).unwrap_or(p).to_string_lossy().replace('\\', "/"))
            .collect(),
        girate,
        file_codice: Vec::new(),
        aggiornamenti_roadmap: Vec::new(),
        traguardo: None,
    };
    // Se qualcosa è stato tolto o cambiato, la prossima build dovrà ripulire il codice di tutto il progetto.
    let toccate: Vec<String> =
        voce.modifiche.iter().filter(|m| m.azione == "riscritta" || m.azione == "eliminata").map(|m| m.pagina.clone()).collect();
    if !toccate.is_empty() {
        let mut ritocchi = leggi_ritocchi(&radice)?;
        let cosa = match risposta.ritocco.trim() {
            "" => voce.messaggio.clone(),
            detto => detto.to_string(),
        };
        ritocchi.push(Ritocco { id: voce.id.clone(), cosa, pagine: toccate });
        scrivi_ritocchi(&radice, &ritocchi)?;
    }
    storia.push(voce.clone());
    scrivi_storia(&radice, &storia)?;
    Ok(voce)
}

/// Annulla ciò che un messaggio ha scritto, se le pagine non sono cambiate nel frattempo.
pub fn annulla(radice: &Path, id_messaggio: &str) -> Esito<VoceChat> {
    let radice = assoluto(radice);
    let mut storia = leggi_storia(&radice)?;
    let Some(posizione) = storia.iter().position(|v| v.id == id_messaggio) else {
        return Err(Errore::nuovo("Non trovo quel messaggio."));
    };
    if storia[posizione].annullato {
        return Err(Errore::nuovo("Quel messaggio è già stato annullato."));
    }
    // Per ogni pagina conta l'ultima modifica: un messaggio può toccare la stessa pagina più volte.
    let mut ultime: std::collections::BTreeMap<&str, &Modifica> = std::collections::BTreeMap::new();
    for m in &storia[posizione].modifiche {
        ultime.insert(m.pagina.as_str(), m);
    }
    for m in ultime.values() {
        let attuale = leggi_testo_pagina(&radice, &m.pagina)?;
        let intatta = if m.azione == "eliminata" { attuale.is_none() } else { attuale.as_deref() == Some(m.dopo.as_str()) };
        if !intatta {
            return Err(Errore(format!(
                "La pagina \"{}\" è cambiata dopo quel messaggio: non posso annullare da solo.",
                m.pagina
            )));
        }
    }
    // Si torna indietro dall'ultima modifica alla prima, così anche due
    // modifiche alla stessa pagina si annullano nell'ordine giusto.
    for m in storia[posizione].modifiche.iter().rev() {
        match &m.prima {
            Some(prima) => scrivi_testo_pagina(&radice, &m.pagina, prima)?,
            None => cancella_pagina(&radice, &m.pagina)?,
        }
    }
    storia[posizione].annullato = true;
    // Un ritocco annullato non va più ripulito dal codice.
    let ritocchi: Vec<Ritocco> = leggi_ritocchi(&radice)?.into_iter().filter(|r| r.id != id_messaggio).collect();
    scrivi_ritocchi(&radice, &ritocchi)?;
    scrivi_storia(&radice, &storia)?;
    Ok(storia[posizione].clone())
}
