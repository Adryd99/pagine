//! La build: dalla pagina al codice, in cinque passi.
//!
//! 1. lettura  2. riepilogo «ho capito che»  3. scrittura del codice  4. controlli  5. blocco
//!
//! Si ricostruisce solo ciò che è cambiato, e nessun agente può rovinare
//! il lavoro di un'altra pagina.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::agenti::{
    esegui, Agente, Interruttore, PaginaCostruita, RichiestaCapisci, RichiestaCoordina, RichiestaLavoro, RichiestaPulizia,
    MESSAGGIO_INTERROTTO,
};
use crate::chat::{leggi_ritocchi, scrivi_ritocchi};
use crate::guida::{guida_attuale, impronta_progetto, leggi_guida, scrivi_guida, Guida};
use crate::blocco::{
    Blocco, ID_INSIEME, allinea_spostamenti, leggi_blocco, leggi_riepilogo, pagine_rimosse, piano, scrivi_blocco, scrivi_riepilogo, Riepilogo,
    Voce,
};
use crate::profili::{coda, profilo_di, Controllo, Modulo, Profilo};
use crate::progetto::{carica_progetto, leggi_valori, slug, unisci_valori, Config, Pagina, Progetto};
use crate::{Errore, Esito};

pub const TENTATIVI_MASSIMI: u32 = 3;

/// Una fotografia della cartella di build: percorso -> contenuto.
type Foto = BTreeMap<String, Vec<u8>>;

// ---------------------------------------------------------------- file della build

/// Dove sta il codice: se `config.codice` è impostato (progetto importato) usa quella cartella,
/// altrimenti chiede al profilo (di solito `<progetto>/build` o `<ferro>/games/<gioco>`).
pub fn dir_build_di(radice: &Path, profilo: &dyn Profilo, config: &Config) -> Esito<PathBuf> {
    if let Some(codice) = config.codice.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let p = PathBuf::from(codice);
        return Ok(if p.is_absolute() { p } else { radice.join(p) });
    }
    profilo.cartella_build(radice, config)
}

fn fotografa_in(dir: &Path, base: &Path, foto: &mut Foto) -> Esito<()> {
    if !dir.exists() {
        return Ok(());
    }
    for voce in fs::read_dir(dir)? {
        let percorso = voce?.path();
        if percorso.is_dir() {
            fotografa_in(&percorso, base, foto)?;
        } else if percorso.is_file() {
            let rel = percorso.strip_prefix(base).unwrap_or(&percorso).to_string_lossy().replace('\\', "/");
            foto.insert(rel, fs::read(&percorso)?);
        }
    }
    Ok(())
}

fn fotografa(dir: &Path) -> Esito<Foto> {
    let mut foto = Foto::new();
    fotografa_in(dir, dir, &mut foto)?;
    Ok(foto)
}

fn scrivi_file(dir: &Path, rel: &str, contenuto: &[u8]) -> Esito<()> {
    let completo = dir.join(rel);
    if let Some(cartella) = completo.parent() {
        fs::create_dir_all(cartella)?;
    }
    fs::write(completo, contenuto)?;
    Ok(())
}

fn cancella_file(dir: &Path, rel: &str) {
    let _ = fs::remove_file(dir.join(rel));
}

/// Riporta la cartella allo stato della fotografia, tranne il file indicato.
fn ripristina(dir: &Path, foto: &Foto, tranne: Option<&str>) -> Esito<()> {
    let ora = fotografa(dir)?;
    for rel in ora.keys() {
        if !foto.contains_key(rel) && Some(rel.as_str()) != tranne {
            cancella_file(dir, rel);
        }
    }
    for (rel, contenuto) in foto {
        if Some(rel.as_str()) == tranne {
            continue;
        }
        if ora.get(rel) != Some(contenuto) {
            scrivi_file(dir, rel, contenuto)?;
        }
    }
    Ok(())
}

/// Rimette a posto i file protetti, se un agente li ha toccati. Restituisce quelli toccati.
fn proteggi(dir: &Path, foto: &Foto, protetti: &BTreeSet<String>) -> Esito<Vec<String>> {
    let ora = fotografa(dir)?;
    let mut toccati = Vec::new();
    for rel in protetti {
        let Some(prima) = foto.get(rel) else { continue };
        if ora.get(rel) != Some(prima) {
            scrivi_file(dir, rel, prima)?;
            toccati.push(rel.clone());
        }
    }
    Ok(toccati)
}

/// Scrive nella build i file che appartengono al motore: i cursori e ciò che serve
/// per collegare tra loro i moduli delle pagine. Gli agenti non possono toccarli.
/// `in_corso` è la pagina che si sta costruendo, che nel blocco non c'è ancora: (indirizzo, modulo).
pub fn sincronizza_supporto(radice: &Path, in_corso: Option<(&str, &str)>) -> Esito<BTreeSet<String>> {
    let progetto = carica_progetto(radice)?;
    let profilo = profilo_di(&progetto.config)?;
    let blocco = leggi_blocco(&progetto.radice)?;
    let dir = dir_build_di(&progetto.radice, profilo.as_ref(), &progetto.config)?;
    fs::create_dir_all(&dir)?;

    let mut moduli: BTreeMap<String, String> = BTreeMap::new();
    for (id, voce) in &blocco.pagine {
        if voce.impronta.is_some() {
            moduli.insert(id.clone(), voce.modulo.clone().unwrap_or_else(|| slug(id)));
        }
    }
    if let Some((id, modulo)) = in_corso {
        moduli.entry(id.to_string()).or_insert_with(|| modulo.to_string());
    }
    let mut elenco: Vec<Modulo> = moduli.into_iter().map(|(id, slug)| Modulo { id, slug }).collect();
    elenco.sort_by(|a, b| a.slug.cmp(&b.slug));

    let file = profilo.supporto(&leggi_valori(&progetto.radice)?, &elenco, &progetto.config)?;
    let mut nomi = BTreeSet::new();
    for (rel, contenuto) in file {
        let completo = dir.join(&rel);
        // Non si riscrive un file identico: i compilatori ricompilano ciò che cambia data.
        let uguale = fs::read(&completo).map(|c| c == contenuto.as_bytes()).unwrap_or(false);
        if !uguale {
            scrivi_file(&dir, &rel, contenuto.as_bytes())?;
        }
        nomi.insert(rel);
    }
    Ok(nomi)
}

// ---------------------------------------------------------------- riepilogo

/// Passi 1 e 2: l'agente legge la pagina e scrive cosa ha capito.
/// Restituisce il riepilogo e i nomi dei cursori nuovi.
pub fn capisci(radice: &Path, id_pagina: &str, agente: &mut dyn Agente) -> Esito<(Riepilogo, Vec<String>)> {
    let progetto = carica_progetto(radice)?;
    let pagina = progetto.pagina(id_pagina)?;
    // La chiave dei cursori resta quella della prima volta, anche se la pagina
    // viene spostata: il codice già scritto continua a trovare i suoi numeri.
    let chiave = leggi_riepilogo(&progetto.radice, &pagina.id)?
        .map(|r| r.chiave)
        .filter(|c| !c.is_empty())
        .unwrap_or_else(|| pagina.id.clone());
    let valori = leggi_valori(&progetto.radice)?;
    let risposta = agente.capisci(&RichiestaCapisci {
        pagina,
        chiave: &chiave,
        relazioni: progetto.relazioni_di(pagina),
        valori_esistenti: &valori,
    })?;
    let riepilogo = Riepilogo {
        chiave: chiave.clone(),
        impronta_testo: pagina.impronta_testo.clone(),
        punti: risposta.punti,
        domande: risposta.domande,
        parti: risposta.parti,
        confermato: false,
    };
    scrivi_riepilogo(&progetto.radice, &pagina.id, &riepilogo)?;
    let nuovi = unisci_valori(&progetto.radice, &chiave, &risposta.valori)?;
    Ok((riepilogo, nuovi))
}

pub fn conferma(radice: &Path, id_pagina: &str) -> Esito<Riepilogo> {
    let progetto = carica_progetto(radice)?;
    let pagina = progetto.pagina(id_pagina)?;
    let Some(mut riepilogo) = leggi_riepilogo(&progetto.radice, &pagina.id)? else {
        return Err(Errore(format!(
            "La pagina \"{}\" non ha ancora un riepilogo. Chiedi prima cosa ha capito l'agente.",
            pagina.id
        )));
    };
    if riepilogo.impronta_testo != pagina.impronta_testo {
        return Err(Errore(format!("Il testo di \"{}\" è cambiato dopo il riepilogo: va rifatto.", pagina.id)));
    }
    if !riepilogo.domande.is_empty() {
        return Err(Errore(format!(
            "\"{}\" ha domande aperte: rispondi alle domande, poi il riepilogo viene rifatto.",
            pagina.id
        )));
    }
    riepilogo.confermato = true;
    scrivi_riepilogo(&progetto.radice, &pagina.id, &riepilogo)?;
    Ok(riepilogo)
}

// ---------------------------------------------------------------- controlli

struct EsitoControllo {
    ok: bool,
    eseguito: bool,
    uscita: String,
}

fn esegui_controllo(profilo: &dyn Profilo, config: &Config, dir_build: &Path, file: &str) -> Esito<EsitoControllo> {
    let completo = dir_build.join(file);
    if !completo.exists() {
        return Ok(EsitoControllo {
            ok: false,
            eseguito: false,
            uscita: format!("Il file dei controlli {file} non è stato scritto."),
        });
    }
    Ok(match profilo.controllo(file, config)? {
        Controllo::Nessuno => EsitoControllo { ok: true, eseguito: false, uscita: String::new() },
        Controllo::Interno(funzione) => {
            let (ok, uscita) = funzione(&completo);
            EsitoControllo { ok, eseguito: true, uscita }
        }
        Controllo::Comando { programma, argomenti, cartella, attesa } => {
            let r = esegui(&programma, &argomenti, Some(cartella.as_deref().unwrap_or(dir_build)), "", attesa);
            EsitoControllo { ok: r.codice == 0, eseguito: true, uscita: format!("{}\n{}", r.uscita, r.errori).trim().to_string() }
        }
    })
}

// ---------------------------------------------------------------- avanzamento

/// I passi che la build fa su una pagina, nell'ordine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Passo {
    Lettura,
    Riepilogo,
    Codice,
    ScritturaControlli,
    Controlli,
}

impl Passo {
    /// Quanta parte del lavoro su una pagina è già fatta quando questo passo comincia.
    pub fn quota(self) -> f32 {
        match self {
            Passo::Lettura => 0.0,
            Passo::Riepilogo => 0.05,
            Passo::Codice => 0.2,
            Passo::ScritturaControlli => 0.65,
            Passo::Controlli => 0.85,
        }
    }

    /// Cosa sta succedendo, a parole.
    pub fn descrizione(self, tentativo: u32) -> String {
        match self {
            Passo::Lettura => "Leggo la pagina e le sue relazioni".to_string(),
            Passo::Riepilogo => "L'agente legge la pagina e scrive cosa ha capito".to_string(),
            Passo::Codice if tentativo > 1 => {
                format!("L'agente corregge il codice (tentativo {tentativo} di {TENTATIVI_MASSIMI})")
            }
            Passo::Codice => "L'agente scrive il codice".to_string(),
            Passo::ScritturaControlli => "Un secondo agente scrive i controlli".to_string(),
            Passo::Controlli => "Eseguo i controlli".to_string(),
        }
    }
}

/// Com'è finita una pagina, in una parola.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EsitoBreve {
    Costruita,
    DaConfermare,
    Domande,
    Fallita,
}

/// Ciò che la build racconta mentre lavora: serve a mostrare una barra di avanzamento.
#[derive(Debug, Clone, PartialEq)]
pub enum Evento {
    /// Una riga libera, per esempio dalla preparazione dell'engine.
    Riga(String),
    /// Le pagine che questa build tocca, nell'ordine.
    Piano { pagine: Vec<String> },
    /// È cominciato un passo su una pagina. `indice` parte da zero.
    Passo { indice: usize, pagina: String, passo: Passo, tentativo: u32 },
    /// Una pagina è finita.
    Fatta { indice: usize, pagina: String, esito: EsitoBreve },
    /// Pagine che la build riprende: mentre lavorava, la persona ha risposto alle domande
    /// o confermato il riepilogo. Si aggiungono in fondo all'elenco.
    Aggiunte { pagine: Vec<String> },
    /// Dopo un ritocco alle pagine, il coordinatore toglie dal codice di tutti i moduli ciò che non c'è più.
    Pulizia,
    /// Il coordinatore sta leggendo tutto il progetto per scrivere la guida comune.
    Coordinamento,
    /// La guida comune è pronta.
    GuidaPronta,
    /// La build è stata fermata su richiesta.
    Interrotta,
}

impl Evento {
    /// La riga da scrivere nell'elenco dei passi, se l'evento ne merita una.
    pub fn riga(&self) -> Option<String> {
        match self {
            Evento::Riga(testo) => Some(testo.clone()),
            Evento::Piano { pagine } => Some(format!("Pagine da costruire: {}", pagine.len())),
            Evento::Passo { pagina, passo, tentativo, .. } => {
                Some(format!("{pagina}: {}", passo.descrizione(*tentativo).to_lowercase()))
            }
            Evento::Fatta { .. } => None,
            Evento::Pulizia => Some("Il coordinatore toglie dal codice ciò che hai rimosso dalle pagine, in tutto il progetto".to_string()),
            Evento::Coordinamento => Some("Il coordinatore legge tutto il progetto e scrive la guida comune".to_string()),
            Evento::GuidaPronta => Some("Guida comune pronta".to_string()),
            Evento::Aggiunte { pagine } if pagine.len() == 1 && pagine[0] == ID_INSIEME => {
                Some("Tutte le pagine sono costruite: il coordinatore mette insieme il gioco".to_string())
            }
            Evento::Aggiunte { pagine } => Some(format!("Riprendo {}: nel frattempo hai risposto o confermato.", pagine.join(", "))),
            Evento::Interrotta => Some("Build interrotta: ciò che era a metà è stato tolto.".to_string()),
        }
    }
}

// ---------------------------------------------------------------- resoconto

#[derive(Debug, Clone, PartialEq)]
pub enum EsitoPagina {
    Costruita { file: Vec<String>, tentativi: u32, controlli_eseguiti: bool },
    DaConfermare { punti: Vec<String> },
    Domande { domande: Vec<String> },
    Fallita { tentativi: u32, dettaglio: String },
}

#[derive(Debug, Clone, PartialEq)]
pub struct VocePagina {
    pub id: String,
    pub esito: EsitoPagina,
    pub avvisi: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Resoconto {
    /// Pagine spostate senza cambiare testo: (da, a).
    pub spostate: Vec<(String, String)>,
    pub rimosse: Vec<String>,
    pub pagine: Vec<VocePagina>,
    /// La build è stata fermata prima della fine. Le pagine già finite restano costruite.
    pub interrotta: bool,
}

// ---------------------------------------------------------------- build

/// Ricostruisce le pagine che ne hanno bisogno.
/// Con `auto` conferma da sola i riepiloghi che non hanno domande.
pub fn build(radice: &Path, agente: &mut dyn Agente, auto: bool, log: &mut dyn FnMut(Evento)) -> Esito<Resoconto> {
    build_interrompibile(radice, agente, auto, log, None, None)
}

// ---------------------------------------------------------------- il gioco intero

/// Dice se il coordinatore deve (ri)mettere insieme il gioco: tutte le pagine sono costruite,
/// e dall'ultima volta qualcosa nel progetto è cambiato.
pub fn serve_insieme(progetto: &Progetto, blocco: &Blocco) -> Esito<bool> {
    let acceso = match progetto.config.insieme {
        Some(scelta) => scelta,
        None => profilo_di(&progetto.config)?.mette_insieme(),
    };
    let costruite = blocco.pagine.iter().any(|(id, voce)| id != ID_INSIEME && voce.impronta.is_some());
    let fatto = blocco.pagine.get(ID_INSIEME).and_then(|v| v.impronta.clone());
    Ok(acceso && costruite && piano(progetto, blocco).is_empty() && fatto != Some(impronta_progetto(progetto)))
}

/// Il compito del coordinatore, scritto come se fosse una pagina: così passa dagli stessi passi
/// (codice, controlli, tentativi, protezione dei file degli altri) di ogni pagina.
fn pagina_insieme(progetto: &Progetto, blocco: &Blocco) -> Pagina {
    let modulo = |id: &str| blocco.pagine.get(id).and_then(|v| v.modulo.clone()).unwrap_or_else(|| slug(id));
    let mut testo = String::from(
        "Questa non è una pagina scritta dalla persona: è il compito del coordinatore.\n\
Tutte le pagine del progetto sono già costruite, ognuna nel suo modulo, e ogni modulo funziona da solo con la sua scena di prova. Manca il gioco intero.\n\
Mettilo insieme: partendo, il gioco deve mostrare ciò che la persona ha descritto, con tutte le parti presenti e collegate.\n\n\
Cosa fare:\n\
- Leggi il codice di ogni modulo per sapere cosa espone davvero.\n\
- Crea o aggiorna ciò con cui il gioco parte (la scena principale, lo stato iniziale): leggi l'engine per sapere qual è. I file che non appartengono a un'altra pagina sono tuoi.\n\
- Nel tuo modulo scrivi solo la colla: ciò che serve perché le parti di domini diversi si parlino come dicono le relazioni e i documenti. Non riscrivere ciò che un modulo fa già.\n\
- Non puoi modificare i moduli delle pagine. Se un modulo non espone ciò che serve, adattati nel tuo modulo e dillo nella risposta finale.\n\
- Non inventare comportamenti che nessuna pagina e nessun documento chiede.\n",
    );
    testo.push_str("\n# Documenti del progetto\n");
    for p in progetto.pagine.iter().filter(|p| p.documento) {
        testo.push_str(&format!("\n## {}\n{}\n", p.id, p.testo));
    }
    testo.push_str("\n# Pagine costruite\n");
    for p in progetto.pagine.iter().filter(|p| !p.documento) {
        testo.push_str(&format!("\n## {} (modulo `{}`)\n{}\n", p.id, modulo(&p.id), p.testo));
    }
    let impronta = impronta_progetto(progetto);
    Pagina {
        id: ID_INSIEME.to_string(),
        dominio: "coordinatore".to_string(),
        testo,
        impronta_testo: impronta.clone(),
        impronta,
        // Il coordinatore vede tutte le relazioni.
        relazioni: progetto.relazioni.iter().map(|r| r.id.clone()).collect(),
        documento: false,
    }
}

/// Ciò che il gioco intero deve fare: non lo scrive un agente, è sempre lo stesso.
fn riepilogo_insieme(pagina: &Pagina) -> Riepilogo {
    Riepilogo {
        chiave: ID_INSIEME.to_string(),
        impronta_testo: pagina.impronta_testo.clone(),
        punti: vec![
            "Il gioco parte sulla sua scena principale senza errori.".to_string(),
            "Nella scena principale ci sono le parti descritte da tutte le pagine costruite.".to_string(),
            "Le parti di domini diversi si parlano come dicono le relazioni.".to_string(),
        ],
        confermato: true,
        ..Default::default()
    }
}

/// Il progetto come lo vede la build: durante il lavoro finale c'è anche il compito del coordinatore.
fn carica_con(radice: &Path, insieme: bool) -> Esito<Progetto> {
    let mut progetto = carica_progetto(radice)?;
    if insieme {
        let compito = pagina_insieme(&progetto, &leggi_blocco(&progetto.radice)?);
        progetto.pagine.push(compito);
    }
    Ok(progetto)
}

/// Fa leggere tutto il progetto al coordinatore e salva la guida comune che scrive.
pub fn coordina(radice: &Path, agente: &mut dyn Agente) -> Esito<Guida> {
    let progetto = carica_progetto(radice)?;
    let profilo = profilo_di(&progetto.config)?;
    let dir_build = dir_build_di(&progetto.radice, profilo.as_ref(), &progetto.config)?;
    let blocco = leggi_blocco(&progetto.radice)?;
    coordina_con(&progetto, profilo.as_ref(), &dir_build, &blocco, agente)
}

fn coordina_con(
    progetto: &Progetto,
    profilo: &dyn Profilo,
    dir_build: &Path,
    blocco: &crate::blocco::Blocco,
    agente: &mut dyn Agente,
) -> Esito<Guida> {
    let precedente = leggi_guida(&progetto.radice)?.map(|g| g.testo);
    let valori = leggi_valori(&progetto.radice)?;
    let costruite = blocco
        .pagine
        .iter()
        .filter(|(_, voce)| voce.impronta.is_some())
        .map(|(id, voce)| PaginaCostruita {
            id: id.clone(),
            modulo: voce.modulo.clone().unwrap_or_else(|| slug(id)),
            file: voce.file.clone(),
        })
        .collect();
    let testo = agente.coordina(&RichiestaCoordina {
        progetto,
        valori: &valori,
        profilo,
        config: &progetto.config,
        dir_build,
        precedente: precedente.as_deref(),
        costruite,
    })?;
    let guida = Guida { impronta: impronta_progetto(progetto), testo };
    scrivi_guida(&progetto.radice, &guida)?;
    Ok(guida)
}

/// Lo stato di una pagina che conta per decidere se riprovarla nella stessa build:
/// il suo testo, e a che punto è il suo riepilogo. Se la persona risponde a una domanda
/// o conferma il riepilogo mentre la build lavora, questa firma cambia.
fn firma_pagina(radice: &Path, progetto: &crate::progetto::Progetto, id: &str) -> Esito<String> {
    let pagina = progetto.pagina(id)?;
    let riepilogo = match leggi_riepilogo(radice, id)? {
        Some(r) if r.impronta_testo == pagina.impronta_testo => format!("{}:{}", r.confermato, r.domande.len()),
        _ => "da fare".to_string(),
    };
    Ok(format!("{}|{riepilogo}", pagina.impronta))
}

/// Un file porta il nome di un modulo quando comincia con quel nome: `armi_pugnale.rs`,
/// `armi_pugnale_prova.ron`. Serve a riconoscere i file di una pagina rimasti da una build
/// chiusa a metà, che altrimenti non apparterrebbero a nessuno.
fn porta_il_nome(rel: &str, modulo: &str) -> bool {
    let nome = rel.rsplit('/').next().unwrap_or(rel);
    match nome.strip_prefix(modulo) {
        Some(resto) => resto.is_empty() || resto.starts_with('.') || resto.starts_with('_'),
        None => false,
    }
}

/// Con `solo` si costruisce una pagina soltanto, lasciando le altre come sono.
///
/// Come [`build`], ma si può fermare: quando l'interruttore lo chiede, il lavoro in corso
/// viene tolto dalla cartella di build e le pagine già finite restano costruite.
pub fn build_interrompibile(
    radice: &Path,
    agente: &mut dyn Agente,
    auto: bool,
    log: &mut dyn FnMut(Evento),
    interruttore: Option<&Interruttore>,
    solo: Option<&str>,
) -> Esito<Resoconto> {
    if let Some(i) = interruttore {
        agente.imposta_interruttore(i.clone());
    }
    let fermata = || interruttore.map(|i| i.richiesto()).unwrap_or(false);
    let mut progetto = carica_progetto(radice)?;
    let radice = progetto.radice.clone();
    let profilo = profilo_di(&progetto.config)?;
    let profilo = profilo.as_ref();
    let dir_build = dir_build_di(&radice, profilo, &progetto.config)?;
    let mut blocco = leggi_blocco(&radice)?;
    let mut resoconto = Resoconto::default();

    profilo.prepara(&progetto.config, &dir_build, &mut |riga| log(Evento::Riga(riga.to_string())))?;

    resoconto.spostate = allinea_spostamenti(&progetto, &mut blocco)?;

    // Le pagine cancellate portano via il loro codice.
    for id in pagine_rimosse(&progetto, &blocco) {
        if let Some(voce) = blocco.pagine.remove(&id) {
            for rel in voce.file.iter().chain(voce.controllo.iter()) {
                cancella_file(&dir_build, rel);
            }
        }
        resoconto.rimosse.push(id);
    }
    scrivi_blocco(&radice, &blocco)?;
    sincronizza_supporto(&radice, None)?;

    // Se la persona ha tolto o cambiato qualcosa, prima di tutto si ripulisce il codice di tutto il progetto.
    // Senza questo passo un modulo resterebbe appeso a ciò che non esiste più, e nessun controllo passerebbe.
    let ritocchi = leggi_ritocchi(&radice)?;
    if !ritocchi.is_empty() && !fermata() {
        if blocco.pagine.values().any(|v| v.impronta.is_some()) {
            log(Evento::Pulizia);
            let esito = agente.pulisci(&RichiestaPulizia {
                ritocchi: &ritocchi,
                eliminate: &resoconto.rimosse,
                profilo,
                config: &progetto.config,
                dir_build: &dir_build,
            });
            // I file del motore tornano com'erano, qualunque cosa sia successa.
            sincronizza_supporto(&radice, None)?;
            match esito {
                Ok(()) => {}
                Err(_) if fermata() => {
                    resoconto.interrotta = true;
                    log(Evento::Interrotta);
                    return Ok(resoconto);
                }
                Err(e) => return Err(e),
            }
        }
        scrivi_ritocchi(&radice, &[])?;
    }

    // La build fa più giri. Dopo il primo, riprende le pagine che si erano fermate per una domanda
    // o per una conferma, se nel frattempo la persona ha risposto o confermato.
    // Per ogni pagina affrontata si ricorda la sua firma: si riprova solo se è cambiata.
    let mut affrontate: BTreeMap<String, String> = BTreeMap::new();
    let mut gia_elencate = 0usize;
    let mut primo_giro = true;
    // L'ultimo giro è del coordinatore, che mette insieme il gioco: una volta sola per build.
    let mut insieme;
    let mut insieme_fatto = false;
    loop {
    insieme = false;
    progetto = carica_progetto(&radice)?;
    let mut da_fare = piano(&progetto, &blocco);
    if da_fare.is_empty() && solo.is_none() && !insieme_fatto && !fermata() && serve_insieme(&progetto, &blocco)? {
        insieme = true;
        insieme_fatto = true;
        progetto = carica_con(&radice, true)?;
        da_fare = vec![ID_INSIEME.to_string()];
    }
    if let Some(unica) = solo {
        da_fare.retain(|id| id == unica);
    }
    let mut cambiate = Vec::new();
    for id in da_fare {
        if affrontate.get(&id) != Some(&firma_pagina(&radice, &progetto, &id)?) {
            cambiate.push(id);
        }
    }
    let da_fare = cambiate;
    if primo_giro {
        log(Evento::Piano { pagine: da_fare.clone() });
        primo_giro = false;
        // Prima delle pagine lavora il coordinatore, se il progetto è cambiato dall'ultima guida.
        // La guida riguarda le pagine vere: il compito finale del coordinatore non ne fa parte.
        let vero = carica_progetto(&radice)?;
        if !da_fare.is_empty() && !fermata() && guida_attuale(&vero)?.is_none() {
            log(Evento::Coordinamento);
            match coordina_con(&vero, profilo, &dir_build, &blocco, agente) {
                Ok(_) => log(Evento::GuidaPronta),
                Err(_) if fermata() => {
                    resoconto.interrotta = true;
                    break;
                }
                Err(e) => return Err(e),
            }
        }
    } else if !da_fare.is_empty() {
        log(Evento::Aggiunte { pagine: da_fare.clone() });
    }
    if da_fare.is_empty() {
        break;
    }

    let guida = leggi_guida(&radice)?.map(|g| g.testo).unwrap_or_default();
    'pagine: for (posizione, id) in da_fare.iter().enumerate() {
        let indice = gia_elencate + posizione;
        if fermata() {
            resoconto.interrotta = true;
            break;
        }
        // Il riepilogo può aver aggiunto cursori: si rilegge il progetto a ogni pagina.
        progetto = carica_con(&radice, insieme)?;
        let pagina = progetto.pagina(id)?.clone();
        let passo = |passo: Passo, tentativo: u32| Evento::Passo { indice, pagina: pagina.id.clone(), passo, tentativo };
        let fatta = |esito: EsitoBreve| Evento::Fatta { indice, pagina: pagina.id.clone(), esito };
        log(passo(Passo::Lettura, 0));

        let mut riepilogo = match leggi_riepilogo(&radice, &pagina.id)? {
            _ if insieme => riepilogo_insieme(&pagina),
            Some(r) if r.impronta_testo == pagina.impronta_testo => r,
            _ => {
                log(passo(Passo::Riepilogo, 0));
                match capisci(&radice, &pagina.id, agente) {
                    Ok((riepilogo, _)) => riepilogo,
                    Err(_) if fermata() => {
                        resoconto.interrotta = true;
                        break 'pagine;
                    }
                    Err(e) => return Err(e),
                }
            }
        };
        if !riepilogo.domande.is_empty() {
            affrontate.insert(pagina.id.clone(), firma_pagina(&radice, &carica_progetto(&radice)?, &pagina.id)?);
            log(fatta(EsitoBreve::Domande));
            resoconto.pagine.push(VocePagina {
                id: pagina.id.clone(),
                esito: EsitoPagina::Domande { domande: riepilogo.domande.clone() },
                avvisi: Vec::new(),
            });
            continue;
        }
        if !riepilogo.confermato {
            if !auto {
                affrontate.insert(pagina.id.clone(), firma_pagina(&radice, &carica_progetto(&radice)?, &pagina.id)?);
                log(fatta(EsitoBreve::DaConfermare));
                resoconto.pagine.push(VocePagina {
                    id: pagina.id.clone(),
                    esito: EsitoPagina::DaConfermare { punti: riepilogo.punti.clone() },
                    avvisi: Vec::new(),
                });
                continue;
            }
            riepilogo = conferma(&radice, &pagina.id)?;
        }

        let voce = blocco.pagine.get(&pagina.id).cloned();
        // Il nome del modulo resta quello della prima build, anche se la pagina viene spostata.
        let modulo = voce.as_ref().and_then(|v| v.modulo.clone()).unwrap_or_else(|| slug(&pagina.id));
        let file_motore = sincronizza_supporto(&radice, Some((&pagina.id, &modulo)))?;
        let valori = leggi_valori(&radice)?;
        let file_suoi_prima: Vec<String> = voce.as_ref().map(|v| v.file.clone()).unwrap_or_default();
        let file_controllo =
            voce.as_ref().and_then(|v| v.controllo.clone()).unwrap_or_else(|| profilo.file_controllo(&modulo));

        let mut file_altrui: BTreeSet<String> = BTreeSet::new();
        for (altro_id, altra) in &blocco.pagine {
            if altro_id != &pagina.id {
                file_altrui.extend(altra.file.iter().cloned());
                file_altrui.extend(altra.controllo.iter().cloned());
            }
        }
        let protetti: BTreeSet<String> = file_altrui.union(&file_motore).cloned().collect();
        let e_suo = |rel: &String, prima: &Foto, dopo: &Foto| {
            !protetti.contains(rel)
                && rel != &file_controllo
                && (file_suoi_prima.contains(rel) || prima.get(rel) != dopo.get(rel) || porta_il_nome(rel, &modulo))
        };

        let prima = fotografa(&dir_build)?;
        let mut risultato = EsitoControllo { ok: false, eseguito: false, uscita: String::new() };
        // None: i controlli non sono ancora stati scritti. Some(None): l'agente non li ha scritti.
        let mut controllo_fissato: Option<Option<Vec<u8>>> = None;
        let mut avvisi = Vec::new();
        let mut tentativo = 0;
        // Se un agente si ferma con un errore, o la build viene interrotta, il lavoro resta a metà.
        let mut guasto: Option<Errore> = None;

        while tentativo < TENTATIVI_MASSIMI && !risultato.ok {
            tentativo += 1;
            log(passo(Passo::Codice, tentativo));
            let errore_precedente = if tentativo > 1 { risultato.uscita.clone() } else { String::new() };
            let mut richiesta = RichiestaLavoro {
                pagina: &pagina,
                riepilogo: &riepilogo,
                relazioni: progetto.relazioni_di(&pagina),
                valori: &valori,
                profilo,
                config: &progetto.config,
                modulo: &modulo,
                dir_build: &dir_build,
                file_suoi: file_suoi_prima.clone(),
                file_altrui: file_altrui.iter().cloned().collect(),
                file_controllo: &file_controllo,
                tentativo,
                errore_precedente: &errore_precedente,
                guida: &guida,
            };
            if let Err(e) = agente.scrivi(&richiesta) {
                guasto = Some(e);
                break;
            }
            if fermata() {
                guasto = Some(Errore::nuovo(MESSAGGIO_INTERROTTO));
                break;
            }

            for rel in proteggi(&dir_build, &prima, &protetti)? {
                avvisi.push(format!("L'agente ha provato a modificare {rel}: rimesso com'era."));
            }

            match controllo_fissato.clone() {
                None => {
                    // Chi scrive il codice non scrive i controlli: se ne ha creato uno, si scarta.
                    if !prima.contains_key(&file_controllo) {
                        cancella_file(&dir_build, &file_controllo);
                    }
                    let dopo_scrittura = fotografa(&dir_build)?;
                    richiesta.file_suoi =
                        dopo_scrittura.keys().filter(|rel| e_suo(rel, &prima, &dopo_scrittura)).cloned().collect();
                    log(passo(Passo::ScritturaControlli, tentativo));
                    if let Err(e) = agente.controlla(&richiesta) {
                        guasto = Some(e);
                        break;
                    }
                    if fermata() {
                        guasto = Some(Errore::nuovo(MESSAGGIO_INTERROTTO));
                        break;
                    }
                    // Chi controlla può scrivere solo il file dei controlli.
                    ripristina(&dir_build, &dopo_scrittura, Some(&file_controllo))?;
                    controllo_fissato = Some(fs::read(dir_build.join(&file_controllo)).ok());
                }
                Some(Some(contenuto)) => {
                    // Nei tentativi successivi i controlli restano quelli del primo.
                    scrivi_file(&dir_build, &file_controllo, &contenuto)?;
                }
                Some(None) => {}
            }

            log(passo(Passo::Controlli, tentativo));
            risultato = esegui_controllo(profilo, &progetto.config, &dir_build, &file_controllo)?;
        }

        if let Some(errore) = guasto {
            // Un lavoro lasciato a metà non resta nella build: si torna a com'era prima di questa pagina.
            ripristina(&dir_build, &prima, None)?;
            sincronizza_supporto(&radice, None)?;
            if fermata() {
                resoconto.interrotta = true;
                break 'pagine;
            }
            return Err(errore);
        }

        if risultato.ok {
            let dopo = fotografa(&dir_build)?;
            let file_suoi: Vec<String> = dopo.keys().filter(|rel| e_suo(rel, &prima, &dopo)).cloned().collect();
            blocco.pagine.insert(
                pagina.id.clone(),
                Voce {
                    impronta: Some(pagina.impronta.clone()),
                    impronta_testo: pagina.impronta_testo.clone(),
                    modulo: Some(modulo.clone()),
                    file: file_suoi.clone(),
                    controllo: Some(file_controllo.clone()),
                    tentativi: tentativo,
                    provata: false,
                    nota: if risultato.eseguito { None } else { Some("controlli scritti ma non eseguiti".to_string()) },
                    errore: None,
                    dettaglio: None,
                },
            );
            resoconto.pagine.push(VocePagina {
                id: pagina.id.clone(),
                esito: EsitoPagina::Costruita {
                    file: file_suoi,
                    tentativi: tentativo,
                    controlli_eseguiti: risultato.eseguito,
                },
                avvisi,
            });
        } else {
            // La build resta com'era prima: niente codice a metà.
            ripristina(&dir_build, &prima, None)?;
            sincronizza_supporto(&radice, None)?;
            let dettaglio = coda(&risultato.uscita, 2000);
            let mut nuova = voce.unwrap_or_else(|| Voce { impronta_testo: pagina.impronta_testo.clone(), ..Default::default() });
            nuova.errore = Some(format!("i controlli non passano dopo {tentativo} tentativi"));
            nuova.dettaglio = Some(dettaglio.clone());
            blocco.pagine.insert(pagina.id.clone(), nuova);
            resoconto.pagine.push(VocePagina {
                id: pagina.id.clone(),
                esito: EsitoPagina::Fallita { tentativi: tentativo, dettaglio },
                avvisi,
            });
        }
        affrontate.insert(pagina.id.clone(), firma_pagina(&radice, &carica_con(&radice, insieme)?, &pagina.id)?);
        log(fatta(if risultato.ok { EsitoBreve::Costruita } else { EsitoBreve::Fallita }));
        scrivi_blocco(&radice, &blocco)?;
    }
    gia_elencate += da_fare.len();
    if resoconto.interrotta {
        break;
    }
    }

    // Una pagina ripresa compare una volta sola nel resoconto, con il suo ultimo esito.
    let mut ultime: Vec<VocePagina> = Vec::new();
    for voce in resoconto.pagine.drain(..).rev() {
        if !ultime.iter().any(|u| u.id == voce.id) {
            ultime.push(voce);
        }
    }
    ultime.reverse();
    resoconto.pagine = ultime;

    if resoconto.interrotta {
        log(Evento::Interrotta);
    }
    Ok(resoconto)
}

// ---------------------------------------------------------------- struttura del codice prodotto

/// Da dove viene un file della cartella di build.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origine {
    /// Codice scritto per una pagina.
    Pagina(String),
    /// I controlli di una pagina.
    Controllo(String),
    /// Un file del motore delle pagine: cursori e collegamenti tra i moduli.
    Motore,
    /// Un file che nessuna pagina ha prodotto, per esempio quelli creati dall'engine.
    Altro,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileBuild {
    /// Il percorso dentro la cartella di build, con le barre in avanti.
    pub percorso: String,
    pub dimensione: u64,
    pub origine: Origine,
}

/// La struttura del codice prodotto: quali file ci sono e quale pagina li ha generati.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Struttura {
    pub cartella: PathBuf,
    pub esiste: bool,
    pub file: Vec<FileBuild>,
}

/// Cartelle che non fanno parte del codice prodotto e possono essere enormi.
const CARTELLE_SALTATE: [&str; 6] = ["target", ".git", "node_modules", ".godot", ".pagine", "dist"];

fn elenca_in(dir: &Path, base: &Path, salta_metadati_pagine: bool, trovati: &mut Vec<(String, u64)>) -> Esito<()> {
    let radice = dir == base;
    for voce in fs::read_dir(dir)? {
        let voce = voce?;
        let percorso = voce.path();
        let nome = voce.file_name().to_string_lossy().into_owned();
        if salta_metadati_pagine && radice && matches!(nome.as_str(), "pagine" | "progetto.json" | "valori.json" | "asset.json") {
            continue;
        }
        if percorso.is_dir() {
            if !CARTELLE_SALTATE.contains(&nome.as_str()) {
                elenca_in(&percorso, base, salta_metadati_pagine, trovati)?;
            }
        } else if percorso.is_file() {
            let rel = percorso.strip_prefix(base).unwrap_or(&percorso).to_string_lossy().replace('\\', "/");
            trovati.push((rel, voce.metadata().map(|m| m.len()).unwrap_or(0)));
        }
    }
    Ok(())
}

pub fn struttura_build(radice: &Path) -> Esito<Struttura> {
    let progetto = carica_progetto(radice)?;
    let profilo = profilo_di(&progetto.config)?;
    let blocco = leggi_blocco(&progetto.radice)?;
    let cartella = dir_build_di(&progetto.radice, profilo.as_ref(), &progetto.config)?;
    if !cartella.exists() {
        return Ok(Struttura { cartella, esiste: false, file: Vec::new() });
    }

    let mut origini: BTreeMap<String, Origine> = BTreeMap::new();
    let mut moduli = Vec::new();
    for (id, voce) in &blocco.pagine {
        for rel in &voce.file {
            origini.insert(rel.clone(), Origine::Pagina(id.clone()));
        }
        if let Some(rel) = &voce.controllo {
            origini.insert(rel.clone(), Origine::Controllo(id.clone()));
        }
        if voce.impronta.is_some() {
            moduli.push(Modulo { id: id.clone(), slug: voce.modulo.clone().unwrap_or_else(|| slug(id)) });
        }
    }
    for (rel, _) in profilo.supporto(&leggi_valori(&progetto.radice)?, &moduli, &progetto.config)? {
        origini.insert(rel, Origine::Motore);
    }

    let mut trovati = Vec::new();
    let stessa_cartella = crate::progetto::assoluto(&cartella) == progetto.radice;
    elenca_in(&cartella, &cartella, stessa_cartella, &mut trovati)?;
    trovati.sort();
    let file = trovati
        .into_iter()
        .map(|(percorso, dimensione)| {
            let origine = origini.get(&percorso).cloned().unwrap_or(Origine::Altro);
            FileBuild { percorso, dimensione, origine }
        })
        .collect();
    Ok(Struttura { cartella, esiste: true, file })
}

/// Quanto testo di un file si mostra, al massimo.
const ANTEPRIMA_MASSIMA: usize = 200_000;

/// Legge un file del codice prodotto, per mostrarlo. Non esce mai dalla cartella di build.
pub fn leggi_file_build(radice: &Path, percorso: &str) -> Esito<String> {
    if percorso.split(['/', '\\']).any(|parte| parte == ".." || parte.is_empty()) || Path::new(percorso).is_absolute() {
        return Err(Errore(format!("Percorso non valido: \"{percorso}\".")));
    }
    let progetto = carica_progetto(radice)?;
    let profilo = profilo_di(&progetto.config)?;
    let cartella = dir_build_di(&progetto.radice, profilo.as_ref(), &progetto.config)?;
    let dati = fs::read(cartella.join(percorso))?;
    let tagliato = dati.len() > ANTEPRIMA_MASSIMA;
    let mut testo = String::from_utf8_lossy(&dati[..dati.len().min(ANTEPRIMA_MASSIMA)]).into_owned();
    if tagliato {
        testo.push_str("\n\n[Il file continua: qui se ne mostra solo l'inizio.]");
    }
    Ok(testo)
}

/// Segna una pagina come provata a mano dalla persona.
pub fn segna_provata(radice: &Path, id_pagina: &str) -> Esito<()> {
    let progetto = carica_progetto(radice)?;
    let pagina = progetto.pagina(id_pagina)?;
    let mut blocco = leggi_blocco(&progetto.radice)?;
    let valida = blocco
        .pagine
        .get(&pagina.id)
        .map(|v| v.errore.is_none() && v.impronta.as_deref() == Some(pagina.impronta.as_str()))
        .unwrap_or(false);
    if !valida {
        return Err(Errore(format!(
            "\"{}\" non è costruita nella sua versione attuale: prima serve una build.",
            pagina.id
        )));
    }
    if let Some(voce) = blocco.pagine.get_mut(&pagina.id) {
        voce.provata = true;
    }
    scrivi_blocco(&progetto.radice, &blocco)
}

/// Cambia un cursore. Non ricostruisce nessuna pagina: aggiorna solo i file del motore.
pub fn imposta_valore(radice: &Path, chiave_pagina: &str, chiave: &str, valore: f64) -> Esito<()> {
    if !valore.is_finite() {
        return Err(Errore::nuovo("Il valore deve essere un numero."));
    }
    let progetto = carica_progetto(radice)?;
    let mut valori = leggi_valori(&progetto.radice)?;
    let Some(cursore) = valori.get_mut(chiave_pagina).and_then(|c| c.get_mut(chiave)) else {
        return Err(Errore(format!("Non trovo il cursore \"{chiave}\" di \"{chiave_pagina}\".")));
    };
    cursore.valore = valore;
    crate::progetto::scrivi_valori(&progetto.radice, &valori)?;
    // Si aggiorna la build solo se esiste già: non si crea nulla per un cursore.
    let profilo = profilo_di(&progetto.config)?;
    let dir = dir_build_di(&progetto.radice, profilo.as_ref(), &progetto.config)?;
    if dir.exists() && progetto.config.codice.is_none() {
        sincronizza_supporto(&progetto.radice, None)?;
    }
    Ok(())
}
