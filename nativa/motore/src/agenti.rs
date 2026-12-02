//! Gli agenti che fanno il lavoro. Tutti offrono le stesse quattro azioni:
//!
//! - `capisci`: legge una pagina e dice cosa ha capito
//! - `scrivi`: scrive il codice nella cartella di build
//! - `controlla`: scrive i controlli nella cartella di build
//! - `archivia`: decide in quale pagina va un messaggio della chat
//!
//! `claude` usa Claude Code. `finto` non usa nessuna AI: serve ai test e a provare l'app.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Deserialize;

use crate::blocco::{Parti, Riepilogo};
use crate::chat::VoceChat;
use crate::profili::Profilo;
use crate::progetto::{slug, Config, ConfigAgente, Pagina, Progetto, Relazione, ValoreProposto, Valori};
use crate::roadmap::{AggiornamentoRoadmap, Milestone, Roadmap, Traguardo};
use crate::{prompt, Errore, Esito};

/// Il tempo massimo per una chiamata all'agente. Rispondere in chat o riassumere una pagina è breve.
/// Scrivere codice no: l'agente legge l'engine e lo compila, e la prima volta la sola compilazione
/// può durare molti minuti. Il limite serve solo a non restare appesi per sempre: per fermarsi prima c'è «Interrompi».
pub fn attesa_per(lavoro: TipoLavoro) -> Duration {
    match lavoro {
        TipoLavoro::Chat | TipoLavoro::Riepilogo => Duration::from_secs(10 * 60),
        TipoLavoro::Coordinatore => Duration::from_secs(30 * 60),
        TipoLavoro::Codice | TipoLavoro::Controlli => Duration::from_secs(60 * 60),
    }
}

// ---------------------------------------------------------------- richieste e risposte

pub struct RichiestaCapisci<'a> {
    pub pagina: &'a Pagina,
    /// La chiave sotto cui stanno i cursori della pagina.
    pub chiave: &'a str,
    pub relazioni: Vec<&'a Relazione>,
    pub valori_esistenti: &'a Valori,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct RispostaCapisci {
    #[serde(default)]
    pub punti: Vec<String>,
    #[serde(default)]
    pub valori: Vec<ValoreProposto>,
    #[serde(default)]
    pub domande: Vec<String>,
    #[serde(default)]
    pub parti: Parti,
}

/// Tutto ciò che serve a un agente per lavorare su una pagina nella cartella di build.
pub struct RichiestaLavoro<'a> {
    pub pagina: &'a Pagina,
    pub riepilogo: &'a Riepilogo,
    pub relazioni: Vec<&'a Relazione>,
    pub valori: &'a Valori,
    pub profilo: &'a dyn Profilo,
    pub config: &'a Config,
    pub modulo: &'a str,
    pub dir_build: &'a Path,
    pub file_suoi: Vec<String>,
    pub file_altrui: Vec<String>,
    pub file_controllo: &'a str,
    pub tentativo: u32,
    pub errore_precedente: &'a str,
    /// La guida comune scritta dal coordinatore; vuota se non c'è.
    pub guida: &'a str,
}

/// Una pagina che ha già il suo codice: serve al coordinatore per non contraddire ciò che esiste.
pub struct PaginaCostruita {
    pub id: String,
    pub modulo: String,
    pub file: Vec<String>,
}

/// Ciò che serve al coordinatore: tutto il progetto, e ciò che è già stato costruito.
pub struct RichiestaCoordina<'a> {
    pub progetto: &'a Progetto,
    pub valori: &'a Valori,
    pub profilo: &'a dyn Profilo,
    pub config: &'a Config,
    pub dir_build: &'a Path,
    /// La guida scritta la volta prima, se c'è: va tenuta stabile dove il progetto non è cambiato.
    pub precedente: Option<&'a str>,
    pub costruite: Vec<PaginaCostruita>,
}

pub struct RichiestaArchivia<'a> {
    pub messaggio: &'a str,
    pub progetto: &'a Progetto,
    /// Gli ultimi scambi della chat, dal più vecchio al più recente: servono a capire
    /// messaggi come «fallo più veloce» o una risposta breve a una domanda.
    pub storia: &'a [VoceChat],
    /// La pagina che la persona ha aperta mentre scrive, se c'è.
    pub pagina_aperta: Option<&'a str>,
    /// I file allegati al messaggio, già copiati dentro il progetto.
    pub allegati: &'a [PathBuf],
    /// Ciò che serve per rispondere, oltre al testo delle pagine: stato, build, codice.
    pub contesto: ContestoChat,
}

/// Ciò che il motore sa di una pagina e che serve per parlarne: a che punto è e dov'è il suo codice.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SchedaPagina {
    /// Lo stato a parole, con il motivo quando c'è.
    pub stato: String,
    pub modulo: Option<String>,
    /// I file di codice della pagina, dentro la cartella del codice.
    pub file: Vec<String>,
    pub controllo: Option<String>,
    /// Il riepilogo «ho capito che», se vale ancora.
    pub punti: Vec<String>,
    pub domande: Vec<String>,
    /// L'ultimo errore dei controlli, se la build non è riuscita.
    pub errore: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ContestoChat {
    /// La cartella del codice, se esiste: l'agente può leggerla.
    pub dir_build: Option<PathBuf>,
    /// Altre cartelle che può leggere, per esempio l'engine.
    pub cartelle_extra: Vec<PathBuf>,
    /// Nella chat di una pagina: la scheda di quella pagina.
    pub scheda: Option<SchedaPagina>,
    /// Nella chat del coordinatore: lo stato di ogni pagina.
    pub stati: Vec<(String, String)>,
    pub guida: Option<String>,
    /// La domanda arriva dal coordinatore, per conto della persona: si risponde soltanto.
    pub girata: bool,
}

/// Una domanda che il coordinatore gira alla pagina responsabile.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct Inoltro {
    #[serde(default)]
    pub pagina: String,
    #[serde(default)]
    pub domanda: String,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct ModificaProposta {
    /// `aggiungi` (se manca), `riscrivi` (il testo è la pagina intera, nuova) oppure `elimina`.
    #[serde(default)]
    pub azione: String,
    #[serde(default)]
    pub pagina: String,
    #[serde(default)]
    pub testo: String,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct RispostaArchivia {
    #[serde(default)]
    pub risposta: String,
    #[serde(default)]
    pub modifiche: Vec<ModificaProposta>,
    #[serde(default)]
    pub domande: Vec<String>,
    /// Solo il coordinatore: le domande da girare alle pagine responsabili.
    #[serde(default)]
    pub inoltra: Vec<Inoltro>,
    /// Se qualcosa è stato tolto o cambiato: cosa, in poche parole. Serve a ripulire il codice.
    #[serde(default)]
    pub ritocco: String,
}

/// Ciò che serve per ripulire il codice dopo che la persona ha tolto o cambiato qualcosa nelle pagine.
pub struct RichiestaPulizia<'a> {
    pub ritocchi: &'a [crate::chat::Ritocco],
    /// Le pagine eliminate dall'ultima build: i loro file sono già stati cancellati.
    pub eliminate: &'a [String],
    pub profilo: &'a dyn Profilo,
    pub config: &'a Config,
    pub dir_build: &'a Path,
}

/// Il modo per fermare un lavoro lungo dall'esterno: chi lavora lo guarda spesso,
/// e si ferma appena vede che è stato chiesto.
#[derive(Debug, Clone, Default)]
pub struct Interruttore(Arc<AtomicBool>);

impl Interruttore {
    pub fn nuovo() -> Self {
        Self::default()
    }

    /// Chiede di fermarsi.
    pub fn interrompi(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn richiesto(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

pub const MESSAGGIO_INTERROTTO: &str = "Interrotto.";

/// Callback thread-safe per ricevere righe di avanzamento live mentre l'agente lavora.
pub type Osservatore = Arc<dyn Fn(&str) + Send + Sync>;

/// Richiesta per generare (o aggiornare) la Roadmap a partire dal GDD.
pub struct RichiestaRoadmap<'a> {
    pub gdd: &'a str,
    pub progetto: &'a Progetto,
    pub roadmap_precedente: Option<&'a Roadmap>,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct PaginaIniziale {
    #[serde(default)]
    pub pagina: String,
    #[serde(default)]
    pub testo: String,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct RispostaRoadmap {
    #[serde(default)]
    pub milestone: Vec<Milestone>,
    #[serde(default)]
    pub pagine_iniziali: Vec<PaginaIniziale>,
}

/// Richiesta per l'agente unico con visione completa sul codice (sia Chat-First sia Build da Diff).
pub struct RichiestaCodice<'a> {
    /// Messaggio della chat oppure istruzione di build dal diff manuale.
    pub richiesta: &'a str,
    /// True se arriva da «Build» su modifiche manuali alle pagine, false se dalla Chat.
    pub da_diff: bool,
    /// Diff esatto delle pagine modificate a mano, se presente.
    pub diff_pagine: Option<&'a str>,
    pub progetto: &'a Progetto,
    pub valori: &'a Valori,
    pub gdd: Option<&'a str>,
    pub roadmap: Option<&'a Roadmap>,
    pub traguardo: Option<&'a Traguardo>,
    pub pagina_aperta: Option<&'a str>,
    pub storia: &'a [VoceChat],
    pub allegati: &'a [PathBuf],
    pub profilo: &'a dyn Profilo,
    pub config: &'a Config,
    pub dir_build: &'a Path,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct RispostaCodice {
    #[serde(default)]
    pub risposta: String,
    /// Breve sintesi tecnica delle modifiche fatte al codice (vuota se solo risposta a una domanda).
    #[serde(default)]
    pub riepilogo_codice: String,
    /// Eventuali nuovi valori regolabili dall'IDE introdotti o richiesti.
    #[serde(default)]
    pub valori: Vec<ValoreSync>,
}

/// Un cursore proposto durante la sincronizzazione dopo una modifica al codice.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct ValoreSync {
    #[serde(default)]
    pub pagina: String,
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

/// Richiesta per il passo di Sync: traduce il diff reale del codice in pagine umane e stato roadmap.
pub struct RichiestaSync<'a> {
    pub richiesta_utente: &'a str,
    pub risposta_codice: &'a str,
    pub diff_codice: &'a str,
    pub file_toccati: &'a [String],
    pub progetto: &'a Progetto,
    pub valori: &'a Valori,
    pub roadmap: Option<&'a Roadmap>,
    pub traguardo: Option<&'a Traguardo>,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct RispostaSync {
    #[serde(default)]
    pub modifiche: Vec<ModificaProposta>,
    #[serde(default)]
    pub valori: Vec<ValoreSync>,
    #[serde(default)]
    pub roadmap: Vec<AggiornamentoRoadmap>,
}

/// Richiesta di reverse-engineering: legge un codebase già esistente (e l'eventuale GDD)
/// per estrarre la struttura a domini/pagine in linguaggio umano, i cursori e la roadmap con stato reale.
pub struct RichiestaAnalisiCodice<'a> {
    pub progetto: &'a Progetto,
    pub gdd: Option<&'a str>,
    pub roadmap_precedente: Option<&'a Roadmap>,
    pub profilo: &'a dyn Profilo,
    pub config: &'a Config,
    pub dir_build: &'a Path,
    pub albero_codice: &'a str,
    pub anteprima_codice: &'a str,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct RispostaAnalisiCodice {
    #[serde(default)]
    pub riepilogo: String,
    #[serde(default)]
    pub pagine: Vec<PaginaIniziale>,
    #[serde(default)]
    pub valori: Vec<ValoreSync>,
    #[serde(default)]
    pub milestone: Vec<Milestone>,
}

pub trait Agente: Send {
    fn nome(&self) -> String;
    /// Dà all'agente l'interruttore da guardare mentre lavora. Chi non sa fermarsi lo ignora.
    fn imposta_interruttore(&mut self, _interruttore: Interruttore) {}
    /// Dà all'agente un osservatore per ricevere aggiornamenti live (file letti/modificati, comandi eseguiti).
    fn imposta_osservatore(&mut self, _osservatore: Osservatore) {}
    fn capisci(&mut self, richiesta: &RichiestaCapisci) -> Esito<RispostaCapisci>;
    /// Toglie dal codice di tutto il progetto ogni traccia di ciò che la persona ha tolto dalle pagine.
    fn pulisci(&mut self, richiesta: &RichiestaPulizia) -> Esito<()>;
    /// Legge tutto il progetto e restituisce la guida comune, come testo.
    fn coordina(&mut self, richiesta: &RichiestaCoordina) -> Esito<String>;
    fn scrivi(&mut self, richiesta: &RichiestaLavoro) -> Esito<()>;
    fn controlla(&mut self, richiesta: &RichiestaLavoro) -> Esito<()>;
    fn archivia(&mut self, richiesta: &RichiestaArchivia) -> Esito<RispostaArchivia>;
    /// Init: trasforma il GDD in Milestone e Traguardi collegati alle pagine.
    fn genera_roadmap(&mut self, richiesta: &RichiestaRoadmap) -> Esito<RispostaRoadmap>;
    /// Agente unico con visione completa sul codice (Ferro / Node / Prova): Chat-First o Applica Diff.
    fn lavora_su_codice(&mut self, richiesta: &RichiestaCodice) -> Esito<RispostaCodice>;
    /// Specchio Vivente: aggiorna le pagine umane, i cursori e la roadmap a partire dal diff reale del codice.
    fn sincronizza_spec(&mut self, richiesta: &RichiestaSync) -> Esito<RispostaSync>;
    /// Importazione di un progetto già esistente: legge il codice (sola lettura) ed estrae struttura, pagine umane e stato roadmap.
    fn analizza_codice(&mut self, richiesta: &RichiestaAnalisiCodice) -> Esito<RispostaAnalisiCodice>;
}

// ---------------------------------------------------------------- processi

pub struct Uscita {
    pub codice: i32,
    pub uscita: String,
    pub errori: String,
}

/// Su Windows molti comandi sono file `.cmd` o `.exe`: si cerca quello giusto nel PATH.
fn trova_programma(nome: &str) -> PathBuf {
    let diretto = Path::new(nome);
    if diretto.components().count() > 1 || !cfg!(windows) {
        return diretto.to_path_buf();
    }
    let estensioni = ["exe", "cmd", "bat"];
    if let Some(percorsi) = std::env::var_os("PATH") {
        for cartella in std::env::split_paths(&percorsi) {
            for est in estensioni {
                let candidato = cartella.join(format!("{nome}.{est}"));
                if candidato.is_file() {
                    return candidato;
                }
            }
        }
    }
    // Fallback Windows per agy installato in %LOCALAPPDATA%\agy\bin\agy.exe anche prima del refresh del PATH.
    if nome.eq_ignore_ascii_case("agy") {
        if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
            let candidato = PathBuf::from(local_app).join("agy").join("bin").join("agy.exe");
            if candidato.is_file() {
                return candidato;
            }
        }
    }
    diretto.to_path_buf()
}

/// Ritorna `true` se `agy` è installato nel PATH o nella cartella standard di Windows.
pub fn agy_disponibile() -> bool {
    let trovato = trova_programma("agy");
    trovato.is_file() || (!cfg!(windows) && Command::new("agy").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok())
}

/// Ferma un processo e tutti quelli che ha avviato. Su Windows un comando `.cmd` avvia
/// altri processi: chiudere solo il primo lascerebbe il lavoro vero in esecuzione.
fn termina(figlio: &mut std::process::Child) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = Command::new("taskkill")
            .args(["/PID", &figlio.id().to_string(), "/T", "/F"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(0x0800_0000)
            .status();
    }
    let _ = figlio.kill();
    let _ = figlio.wait();
}

/// Lancia un programma, gli passa un testo in ingresso e aspetta che finisca, entro un tempo massimo.
pub fn esegui(programma: &str, argomenti: &[String], cartella: Option<&Path>, ingresso: &str, attesa: Duration) -> Uscita {
    esegui_interrompibile(programma, argomenti, cartella, ingresso, attesa, None)
}

/// Come [`esegui`], ma si ferma anche quando l'interruttore lo chiede.
pub fn esegui_interrompibile(
    programma: &str,
    argomenti: &[String],
    cartella: Option<&Path>,
    ingresso: &str,
    attesa: Duration,
    interruttore: Option<&Interruttore>,
) -> Uscita {
    esegui_con_righe(programma, argomenti, cartella, ingresso, attesa, interruttore, None)
}

/// Come [`esegui_interrompibile`], ma notifica in tempo reale ogni riga emessa su `stdout`.
pub fn esegui_con_righe(
    programma: &str,
    argomenti: &[String],
    cartella: Option<&Path>,
    ingresso: &str,
    attesa: Duration,
    interruttore: Option<&Interruttore>,
    su_riga: Option<Box<dyn FnMut(&str) + Send>>,
) -> Uscita {
    let mut comando = Command::new(trova_programma(programma));
    comando.args(argomenti).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    if let Some(c) = cartella {
        comando.current_dir(c);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Nessuna finestra nera che lampeggia quando l'app lancia un comando.
        comando.creation_flags(0x0800_0000);
    }

    let mut figlio = match comando.spawn() {
        Ok(f) => f,
        Err(e) => {
            return Uscita { codice: 1, uscita: String::new(), errori: format!("Non riesco ad avviare \"{programma}\": {e}") }
        }
    };

    let testo = ingresso.to_string();
    let scrittore = figlio.stdin.take().map(|mut stdin| {
        std::thread::spawn(move || {
            let _ = stdin.write_all(testo.as_bytes());
        })
    });
    let stdout_pipe = figlio.stdout.take();
    let fuori = std::thread::spawn(move || {
        let mut raccolto = String::new();
        if let Some(pipe) = stdout_pipe {
            let mut lettore = BufReader::new(pipe);
            let mut su_riga = su_riga;
            let mut riga = String::new();
            loop {
                riga.clear();
                match lettore.read_line(&mut riga) {
                    Ok(0) => break,
                    Ok(_) => {
                        if let Some(cb) = su_riga.as_mut() {
                            cb(riga.trim_end_matches(['\r', '\n']));
                        }
                        raccolto.push_str(&riga);
                    }
                    Err(_) => break,
                }
            }
        }
        raccolto
    });
    let stderr_pipe = figlio.stderr.take();
    let errori = std::thread::spawn(move || {
        let mut dati = Vec::new();
        if let Some(mut f) = stderr_pipe {
            let _ = f.read_to_end(&mut dati);
        }
        String::from_utf8_lossy(&dati).into_owned()
    });

    let inizio = Instant::now();
    let mut scaduto = false;
    let mut interrotto = false;
    let codice = loop {
        match figlio.try_wait() {
            Ok(Some(stato)) => break stato.code().unwrap_or(1),
            Ok(None) if interruttore.map(|i| i.richiesto()).unwrap_or(false) => {
                interrotto = true;
                termina(&mut figlio);
                break 1;
            }
            Ok(None) if inizio.elapsed() > attesa => {
                scaduto = true;
                termina(&mut figlio);
                break 1;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(40)),
            Err(_) => break 1,
        }
    };
    if let Some(s) = scrittore {
        let _ = s.join();
    }
    let uscita = fuori.join().unwrap_or_default();
    let mut errori = errori.join().unwrap_or_default();
    if scaduto {
        errori.push_str("\nTempo scaduto.");
    }
    if interrotto {
        errori.push_str(&format!("\n{MESSAGGIO_INTERROTTO}"));
    }
    Uscita { codice, uscita, errori }
}

/// Estrae il primo oggetto JSON da una risposta di testo.
pub fn estrai_json<T: for<'de> Deserialize<'de>>(testo: &str) -> Esito<T> {
    let (Some(inizio), Some(fine)) = (testo.find('{'), testo.rfind('}')) else {
        return Err(Errore::nuovo("La risposta dell'agente non contiene un oggetto JSON."));
    };
    if fine <= inizio {
        return Err(Errore::nuovo("La risposta dell'agente non contiene un oggetto JSON."));
    }
    serde_json::from_str(&testo[inizio..=fine])
        .map_err(|e| Errore(format!("La risposta dell'agente non è nel formato atteso: {e}")))
}

// ---------------------------------------------------------------- Claude Code

/// I tipi di lavoro che un agente fa. Ognuno può avere un modello e un impegno suoi:
/// archiviare un messaggio è semplice, scrivere codice no.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TipoLavoro {
    Chat,
    Riepilogo,
    Coordinatore,
    Codice,
    Controlli,
}

impl TipoLavoro {
    pub const TUTTI: [TipoLavoro; 5] =
        [TipoLavoro::Chat, TipoLavoro::Riepilogo, TipoLavoro::Coordinatore, TipoLavoro::Codice, TipoLavoro::Controlli];

    /// Il nome usato in `progetto.json`.
    pub fn chiave(self) -> &'static str {
        match self {
            TipoLavoro::Chat => "chat",
            TipoLavoro::Riepilogo => "riepilogo",
            TipoLavoro::Coordinatore => "coordinatore",
            TipoLavoro::Codice => "codice",
            TipoLavoro::Controlli => "controlli",
        }
    }

    pub fn nome(self) -> &'static str {
        match self {
            TipoLavoro::Chat => "Chat",
            TipoLavoro::Riepilogo => "Riepilogo «ho capito che»",
            TipoLavoro::Coordinatore => "Coordinatore (guida comune)",
            TipoLavoro::Codice => "Scrittura del codice",
            TipoLavoro::Controlli => "Scrittura dei controlli",
        }
    }
}

/// I livelli di impegno che Claude Code accetta, dal più leggero al più profondo.
pub const IMPEGNI: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];

fn pieno(valore: &Option<String>) -> Option<String> {
    valore.as_ref().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

/// Modello e impegno per un tipo di lavoro: prima la scelta di quel lavoro, poi quella generale.
/// `None` vuol dire: decide Claude Code.
pub fn scelta_per(agente: &ConfigAgente, lavoro: TipoLavoro) -> (Option<String>, Option<String>) {
    let sua = agente.lavori.get(lavoro.chiave());
    let modello = sua.and_then(|s| pieno(&s.modello)).or_else(|| pieno(&agente.modello));
    let impegno = sua.and_then(|s| pieno(&s.impegno)).or_else(|| pieno(&agente.impegno));
    (modello, impegno)
}

/// Gli argomenti per Claude Code che scelgono modello e impegno di un lavoro.
/// `modello_forzato` (dalla riga di comando) vince su tutto.
pub fn argomenti_modello(agente: &ConfigAgente, lavoro: TipoLavoro, modello_forzato: Option<&str>) -> Esito<Vec<String>> {
    let (modello, impegno) = scelta_per(agente, lavoro);
    let mut argomenti = Vec::new();
    if let Some(m) = modello_forzato.map(str::to_string).or(modello) {
        argomenti.push("--model".to_string());
        argomenti.push(m);
    }
    if let Some(i) = impegno {
        if !IMPEGNI.contains(&i.as_str()) {
            return Err(Errore(format!(
                "Livello di impegno sconosciuto: \"{i}\". Quelli validi sono: {}.",
                IMPEGNI.join(", ")
            )));
        }
        argomenti.push("--effort".to_string());
        argomenti.push(i);
    }
    Ok(argomenti)
}

pub struct ClaudeAgente {
    comando: String,
    config: ConfigAgente,
    modello_forzato: Option<String>,
    interruttore: Option<Interruttore>,
}

/// Gli strumenti concessi a un agente che lavora nella cartella di build.
/// Di base può solo leggere e scrivere file lì dentro. Un profilo può aggiungere
/// cartelle da leggere e alcuni comandi precisi (per esempio `cargo check`).
pub fn argomenti_di_lavoro(profilo: &dyn Profilo, config: &Config) -> Esito<Vec<String>> {
    let extra = profilo.permessi_agente(config)?;
    let strumenti = if extra.comandi.is_empty() { "Read,Write,Edit,Glob,Grep" } else { "Read,Write,Edit,Glob,Grep,Bash" };
    let mut argomenti: Vec<String> =
        vec!["--tools".into(), strumenti.into(), "--permission-mode".into(), "acceptEdits".into()];
    for cartella in &extra.cartelle_extra {
        argomenti.push("--add-dir".into());
        argomenti.push(cartella.to_string_lossy().into_owned());
    }
    if !extra.comandi.is_empty() {
        argomenti.push("--allowedTools".into());
        argomenti.extend(extra.comandi.iter().cloned());
    }
    Ok(argomenti)
}

impl ClaudeAgente {
    fn chiama(&self, lavoro: TipoLavoro, argomenti: &[String], testo: &str, cartella: &Path) -> Esito<String> {
        self.chiama_con_attesa(lavoro, attesa_per(lavoro), argomenti, testo, cartella)
    }

    fn chiama_con_attesa(
        &self,
        lavoro: TipoLavoro,
        attesa: Duration,
        argomenti: &[String],
        testo: &str,
        cartella: &Path,
    ) -> Esito<String> {
        let mut tutti: Vec<String> =
            vec!["-p".into(), "--output-format".into(), "text".into(), "--no-session-persistence".into()];
        tutti.extend(argomenti_modello(&self.config, lavoro, self.modello_forzato.as_deref())?);
        tutti.extend(argomenti.iter().cloned());
        let r = esegui_interrompibile(&self.comando, &tutti, Some(cartella), testo, attesa, self.interruttore.as_ref());
        if r.errori.ends_with("Tempo scaduto.") {
            return Err(Errore(format!(
                "L'agente non ha finito entro {} minuti, e l'ho fermato. Riprova: il lavoro già fatto dall'engine (compilazione) resta, quindi la seconda volta è più veloce.",
                attesa.as_secs() / 60
            )));
        }
        if self.interruttore.as_ref().map(|i| i.richiesto()).unwrap_or(false) {
            return Err(Errore::nuovo(MESSAGGIO_INTERROTTO));
        }
        let insieme = format!("{}{}", r.uscita, r.errori);
        if insieme.contains("Failed to authenticate") || insieme.contains("Invalid API key") {
            return Err(Errore::nuovo(
                "Claude Code non ha effettuato il login. Apri un terminale, avvia \"claude\", fai il login e riprova.",
            ));
        }
        if r.codice != 0 {
            let messaggio = if r.errori.trim().is_empty() { r.uscita.trim() } else { r.errori.trim() };
            let breve: String = messaggio.chars().take(500).collect();
            return Err(Errore(format!("Claude Code si è fermato con un errore: {breve}")));
        }
        Ok(r.uscita)
    }

    /// Una domanda a cui l'agente deve solo rispondere: lavora in una cartella vuota.
    /// `cartelle` sono le cartelle in più che l'agente può leggere, per esempio quella degli allegati.
    fn chiedi(&self, lavoro: TipoLavoro, testo: &str, cartelle: &[PathBuf]) -> Esito<String> {
        self.chiedi_in(lavoro, testo, cartelle, None)
    }

    /// Come [`Self::chiedi`], ma se c'è una cartella di lavoro l'agente parte da lì e può cercarci dentro:
    /// serve a chi deve parlare del codice. Può solo leggere.
    fn chiedi_in(&self, lavoro: TipoLavoro, testo: &str, cartelle: &[PathBuf], lavoro_in: Option<&Path>) -> Esito<String> {
        let vuota = std::env::temp_dir().join(format!("pagine-{}-{}", std::process::id(), ora_in_millisecondi()));
        fs::create_dir_all(&vuota)?;
        let strumenti = if lavoro_in.is_some() { "Read,Glob,Grep" } else { "Read" };
        let mut argomenti: Vec<String> = vec!["--tools".into(), strumenti.into()];
        for cartella in cartelle {
            argomenti.push("--add-dir".into());
            argomenti.push(cartella.to_string_lossy().into_owned());
        }
        let esito = self.chiama(lavoro, &argomenti, testo, lavoro_in.unwrap_or(&vuota));
        let _ = fs::remove_dir_all(&vuota);
        esito
    }
}

fn ora_in_millisecondi() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0)
}

impl Agente for ClaudeAgente {
    fn imposta_interruttore(&mut self, interruttore: Interruttore) {
        self.interruttore = Some(interruttore);
    }

    fn nome(&self) -> String {
        match self.modello_forzato.clone().or_else(|| pieno(&self.config.modello)) {
            Some(m) => format!("claude ({m})"),
            None => "claude".to_string(),
        }
    }

    fn capisci(&mut self, richiesta: &RichiestaCapisci) -> Esito<RispostaCapisci> {
        estrai_json(&self.chiedi(TipoLavoro::Riepilogo, &prompt::capisci(richiesta), &[])?)
    }

    fn coordina(&mut self, r: &RichiestaCoordina) -> Esito<String> {
        // Il coordinatore legge soltanto: il codice già scritto e, se il profilo lo concede, l'engine.
        fs::create_dir_all(r.dir_build)?;
        let mut argomenti: Vec<String> = vec!["--tools".into(), "Read,Glob,Grep".into()];
        for cartella in &r.profilo.permessi_agente(r.config)?.cartelle_extra {
            argomenti.push("--add-dir".into());
            argomenti.push(cartella.to_string_lossy().into_owned());
        }
        let testo = self.chiama(TipoLavoro::Coordinatore, &argomenti, &prompt::coordina(r)?, r.dir_build)?;
        if testo.trim().is_empty() {
            return Err(Errore::nuovo("Il coordinatore non ha scritto nessuna guida."));
        }
        Ok(testo.trim().to_string())
    }

    fn pulisci(&mut self, r: &RichiestaPulizia) -> Esito<()> {
        // Qui il coordinatore può scrivere in tutti i moduli: è l'unico momento in cui succede.
        self.chiama(TipoLavoro::Coordinatore, &argomenti_di_lavoro(r.profilo, r.config)?, &prompt::pulisci(r)?, r.dir_build)
            .map(|_| ())
    }

    fn scrivi(&mut self, r: &RichiestaLavoro) -> Esito<()> {
        self.chiama(TipoLavoro::Codice, &argomenti_di_lavoro(r.profilo, r.config)?, &prompt::scrivi(r)?, r.dir_build).map(|_| ())
    }

    fn controlla(&mut self, r: &RichiestaLavoro) -> Esito<()> {
        self.chiama(TipoLavoro::Controlli, &argomenti_di_lavoro(r.profilo, r.config)?, &prompt::controlla(r)?, r.dir_build)
            .map(|_| ())
    }

    fn archivia(&mut self, richiesta: &RichiestaArchivia) -> Esito<RispostaArchivia> {
        // L'agente deve poter aprire gli allegati: gli si concede la loro cartella.
        let mut cartelle: Vec<PathBuf> = Vec::new();
        for allegato in richiesta.allegati {
            if let Some(cartella) = allegato.parent() {
                if !cartelle.iter().any(|c| c == cartella) {
                    cartelle.push(cartella.to_path_buf());
                }
            }
        }
        for cartella in &richiesta.contesto.cartelle_extra {
            if !cartelle.contains(cartella) {
                cartelle.push(cartella.clone());
            }
        }
        let codice = richiesta.contesto.dir_build.as_deref();
        estrai_json(&self.chiedi_in(TipoLavoro::Chat, &prompt::archivia(richiesta), &cartelle, codice)?)
    }

    fn genera_roadmap(&mut self, r: &RichiestaRoadmap) -> Esito<RispostaRoadmap> {
        estrai_json(&self.chiedi(TipoLavoro::Coordinatore, &prompt::genera_roadmap(r), &[])?)
    }

    fn lavora_su_codice(&mut self, r: &RichiestaCodice) -> Esito<RispostaCodice> {
        fs::create_dir_all(r.dir_build)?;
        let mut argomenti = argomenti_di_lavoro(r.profilo, r.config)?;
        for allegato in r.allegati {
            if let Some(cartella) = allegato.parent() {
                let s = cartella.to_string_lossy().into_owned();
                if !argomenti.contains(&s) {
                    argomenti.push("--add-dir".into());
                    argomenti.push(s);
                }
            }
        }
        let lavoro = if r.da_diff { TipoLavoro::Codice } else { TipoLavoro::Chat };
        // Anche dalla chat l'agente modifica e compila codice reale: concediamo l'attesa da lavoro su codice (60 min).
        let testo = self.chiama_con_attesa(
            lavoro,
            attesa_per(TipoLavoro::Codice),
            &argomenti,
            &prompt::lavora_su_codice(r)?,
            r.dir_build,
        )?;
        match estrai_json::<RispostaCodice>(&testo) {
            Ok(parsed)
                if !parsed.risposta.trim().is_empty()
                    || !parsed.riepilogo_codice.trim().is_empty()
                    || !parsed.valori.is_empty() =>
            {
                Ok(parsed)
            }
            _ => Ok(RispostaCodice {
                risposta: testo.trim().to_string(),
                riepilogo_codice: String::new(),
                valori: Vec::new(),
            }),
        }
    }

    fn sincronizza_spec(&mut self, r: &RichiestaSync) -> Esito<RispostaSync> {
        estrai_json(&self.chiedi(TipoLavoro::Riepilogo, &prompt::sincronizza_spec(r), &[])?)
    }

    fn analizza_codice(&mut self, r: &RichiestaAnalisiCodice) -> Esito<RispostaAnalisiCodice> {
        let extra = r.profilo.permessi_agente(r.config)?.cartelle_extra;
        estrai_json(&self.chiedi_in(TipoLavoro::Coordinatore, &prompt::analizza_codice(r), &extra, Some(r.dir_build))?)
    }
}

// ---------------------------------------------------------------- Antigravity CLI (agy)

pub struct AgyAgente {
    comando: String,
    config: ConfigAgente,
    modello_forzato: Option<String>,
    interruttore: Option<Interruttore>,
    osservatore: Option<Osservatore>,
}

fn nome_breve_percorso(p: &str) -> String {
    let pulito = p.trim();
    let parti: Vec<&str> = pulito.split(['/', '\\']).filter(|s| !s.is_empty()).collect();
    match parti.as_slice() {
        [.., a, b] => format!("{a}/{b}"),
        [solo] => (*solo).to_string(),
        [] => pulito.to_string(),
    }
}

/// Traduce una riga JSONL di `agy --output-format stream-json` in una frase breve leggibile nella UI.
fn descrivi_evento_agy(riga: &str, ultimo_step_risposta: &mut Option<u64>) -> Option<String> {
    let val: serde_json::Value = serde_json::from_str(riga).ok()?;
    match val.get("event").and_then(|v| v.as_str()) {
        Some("init") => {
            let modello = val.pointer("/init/model").and_then(|v| v.as_str()).unwrap_or("agy");
            Some(format!("Avviato agy ({modello})…"))
        }
        Some("step_update") => {
            let su = val.get("step_update")?;
            let stato = su.get("state").and_then(|v| v.as_str()).unwrap_or("");
            let tipo = su.get("step_type").and_then(|v| v.as_str()).unwrap_or("");
            if tipo == "tool" && stato == "ACTIVE" {
                let tool = su.get("tool_name").and_then(|v| v.as_str()).unwrap_or("strumento");
                let params = su.pointer("/tool_info/parameters");
                let percorso = params
                    .and_then(|p| {
                        p.get("Path")
                            .or_else(|| p.get("TargetFile"))
                            .or_else(|| p.get("FilePath"))
                            .or_else(|| p.get("AbsolutePath"))
                            .or_else(|| p.get("DirectoryPath"))
                            .or_else(|| p.get("SearchPath"))
                    })
                    .and_then(|v| v.as_str())
                    .map(nome_breve_percorso);
                return Some(match tool {
                    "read_file" | "view_file" => match percorso {
                        Some(p) => format!("📖 Leggo {p}"),
                        None => "📖 Leggo un file…".to_string(),
                    },
                    "edit_file" | "replace_file_content" | "multi_replace_file_content" | "write_file" | "write_to_file" => {
                        match percorso {
                            Some(p) => format!("✏️ Modifico {p}"),
                            None => "✏️ Modifico il codice…".to_string(),
                        }
                    }
                    "run_command" => {
                        let cmd = params
                            .and_then(|p| p.get("CommandLine").or_else(|| p.get("command")))
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .trim();
                        let breve: String = cmd.chars().take(58).collect();
                        if breve.is_empty() {
                            "⚙️ Eseguo un comando…".to_string()
                        } else {
                            format!("⚙️ Eseguo: {breve}")
                        }
                    }
                    "grep_search" | "find_by_name" | "list_dir" => match percorso {
                        Some(p) => format!("🔍 Esploro {p}"),
                        None => "🔍 Cerco nel codice…".to_string(),
                    },
                    altro => format!("🔧 {altro}"),
                });
            }
            if tipo == "agent_response" && stato == "ACTIVE" {
                let idx = su.get("step_index").and_then(|v| v.as_u64());
                if *ultimo_step_risposta != idx {
                    *ultimo_step_risposta = idx;
                    return Some("💬 Elaboro la risposta…".to_string());
                }
            }
            None
        }
        _ => None,
    }
}

/// Ricava la risposta finale dall'output JSONL di `agy --output-format stream-json`.
fn estrai_risposta_stream_agy(uscita: &str) -> Result<String, String> {
    let mut finale: Option<String> = None;
    let mut delta = String::new();
    let mut parsed_any = false;
    for riga in uscita.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let Ok(val) = serde_json::from_str::<serde_json::Value>(riga) else { continue };
        parsed_any = true;
        match val.get("event").and_then(|v| v.as_str()) {
            Some("result") => {
                if let Some(res) = val.get("result") {
                    let status = res.get("status").and_then(|v| v.as_str()).unwrap_or("SUCCESS");
                    if status != "SUCCESS" {
                        let err = res
                            .get("error")
                            .or_else(|| res.get("message"))
                            .and_then(|v| v.as_str())
                            .unwrap_or(status);
                        return Err(err.to_string());
                    }
                    if let Some(resp) = res.get("response").and_then(|v| v.as_str()) {
                        finale = Some(resp.to_string());
                    }
                }
            }
            Some("step_update") => {
                if val.pointer("/step_update/step_type").and_then(|v| v.as_str()) == Some("agent_response") {
                    if let Some(d) = val.pointer("/step_update/text_delta").and_then(|v| v.as_str()) {
                        delta.push_str(d);
                    }
                }
            }
            _ => {}
        }
    }
    if let Some(resp) = finale {
        Ok(resp)
    } else if !delta.trim().is_empty() {
        Ok(delta)
    } else if !parsed_any {
        Ok(uscita.to_string())
    } else {
        Ok(String::new())
    }
}

/// Gli argomenti per `agy` quando lavora sul codice nella cartella di build.
pub fn argomenti_lavoro_agy(profilo: &dyn Profilo, config: &Config) -> Esito<Vec<String>> {
    let extra = profilo.permessi_agente(config)?;
    let mut argomenti: Vec<String> = vec!["--mode".into(), "accept-edits".into()];
    if !extra.comandi.is_empty() {
        // In modalità headless (-p) serve approvare i comandi del profilo (es. cargo check/test).
        argomenti.push("--dangerously-skip-permissions".into());
    }
    for cartella in &extra.cartelle_extra {
        argomenti.push("--add-dir".into());
        argomenti.push(cartella.to_string_lossy().into_owned());
    }
    Ok(argomenti)
}

impl AgyAgente {
    fn chiama(&self, lavoro: TipoLavoro, argomenti: &[String], testo: &str, cartella: &Path) -> Esito<String> {
        self.chiama_con_attesa(lavoro, attesa_per(lavoro), argomenti, testo, cartella)
    }

    fn chiama_con_attesa(
        &self,
        lavoro: TipoLavoro,
        attesa: Duration,
        argomenti: &[String],
        testo: &str,
        cartella: &Path,
    ) -> Esito<String> {
        let mut tutti: Vec<String> = vec![
            "--output-format".into(),
            "stream-json".into(),
            "--disable-slash-commands".into(),
        ];
        tutti.extend(argomenti_modello(&self.config, lavoro, self.modello_forzato.as_deref())?);
        tutti.extend(argomenti.iter().cloned());

        // Su Windows la riga di comando ha un limite di ~32 KB: se il prompt è molto lungo
        // lo salviamo in un file temporaneo e chiediamo ad agy di leggerlo.
        let mut temp_prompt: Option<PathBuf> = None;
        if testo.len() <= 20_000 {
            tutti.push("-p".into());
            tutti.push(testo.to_string());
        } else {
            let dir_tmp = std::env::temp_dir();
            let file_tmp = dir_tmp.join(format!("pagine-agy-{}-{}.txt", std::process::id(), ora_in_millisecondi()));
            fs::write(&file_tmp, testo)?;
            tutti.push("--add-dir".into());
            tutti.push(dir_tmp.to_string_lossy().into_owned());
            tutti.push("-p".into());
            tutti.push(format!(
                "Read the file {} completely and follow all instructions inside it. Reply ONLY with the requested output.",
                file_tmp.display()
            ));
            temp_prompt = Some(file_tmp);
        }

        let osservatore = self.osservatore.clone();
        let su_riga: Option<Box<dyn FnMut(&str) + Send>> = osservatore.map(|oss| {
            let mut ultimo_step: Option<u64> = None;
            Box::new(move |riga: &str| {
                if let Some(msg) = descrivi_evento_agy(riga, &mut ultimo_step) {
                    oss(&msg);
                }
            }) as Box<dyn FnMut(&str) + Send>
        });

        let r = esegui_con_righe(&self.comando, &tutti, Some(cartella), "", attesa, self.interruttore.as_ref(), su_riga);
        if let Some(f) = temp_prompt {
            let _ = fs::remove_file(f);
        }

        if r.errori.ends_with("Tempo scaduto.") {
            return Err(Errore(format!(
                "Antigravity CLI (agy) non ha finito entro {} minuti, e l'ho fermato. Riprova.",
                attesa.as_secs() / 60
            )));
        }
        if self.interruttore.as_ref().map(|i| i.richiesto()).unwrap_or(false) {
            return Err(Errore::nuovo(MESSAGGIO_INTERROTTO));
        }
        let insieme = format!("{}{}", r.uscita, r.errori);
        if insieme.contains("not logged in") || insieme.contains("Failed to authenticate") || insieme.contains("unauthenticated") {
            return Err(Errore::nuovo(
                "Antigravity CLI (agy) non ha effettuato il login. Apri un terminale, avvia \"agy\", fai il login e riprova.",
            ));
        }
        if r.codice != 0 {
            let messaggio = if r.errori.trim().is_empty() { r.uscita.trim() } else { r.errori.trim() };
            let breve: String = messaggio.chars().take(500).collect();
            return Err(Errore(format!("Antigravity CLI (agy) si è fermato con un errore: {breve}")));
        }
        let estratta = match estrai_risposta_stream_agy(&r.uscita) {
            Ok(testo) => testo,
            Err(err) => return Err(Errore(format!("Antigravity CLI (agy) ha restituito un errore: {err}"))),
        };
        if estratta.trim().is_empty() {
            let err = r.errori.trim();
            if !err.is_empty() {
                let breve: String = err.chars().take(500).collect();
                return Err(Errore(format!("Antigravity CLI (agy) non ha prodotto risposta: {breve}")));
            }
            return Err(Errore::nuovo("Antigravity CLI (agy) ha terminato senza produrre nessuna risposta."));
        }
        Ok(estratta)
    }

    fn chiedi(&self, lavoro: TipoLavoro, testo: &str, cartelle: &[PathBuf]) -> Esito<String> {
        self.chiedi_in(lavoro, testo, cartelle, None)
    }

    fn chiedi_in(&self, lavoro: TipoLavoro, testo: &str, cartelle: &[PathBuf], lavoro_in: Option<&Path>) -> Esito<String> {
        let vuota = std::env::temp_dir().join(format!("pagine-agy-{}-{}", std::process::id(), ora_in_millisecondi()));
        fs::create_dir_all(&vuota)?;
        let mut argomenti: Vec<String> = Vec::new();
        for cartella in cartelle {
            argomenti.push("--add-dir".into());
            argomenti.push(cartella.to_string_lossy().into_owned());
        }
        let esito = self.chiama(lavoro, &argomenti, testo, lavoro_in.unwrap_or(&vuota));
        let _ = fs::remove_dir_all(&vuota);
        esito
    }
}

impl Agente for AgyAgente {
    fn imposta_interruttore(&mut self, interruttore: Interruttore) {
        self.interruttore = Some(interruttore);
    }

    fn imposta_osservatore(&mut self, osservatore: Osservatore) {
        self.osservatore = Some(osservatore);
    }

    fn nome(&self) -> String {
        match self.modello_forzato.clone().or_else(|| pieno(&self.config.modello)) {
            Some(m) => format!("agy ({m})"),
            None => "agy".to_string(),
        }
    }

    fn capisci(&mut self, richiesta: &RichiestaCapisci) -> Esito<RispostaCapisci> {
        estrai_json(&self.chiedi(TipoLavoro::Riepilogo, &prompt::capisci(richiesta), &[])?)
    }

    fn coordina(&mut self, r: &RichiestaCoordina) -> Esito<String> {
        fs::create_dir_all(r.dir_build)?;
        let mut argomenti: Vec<String> = Vec::new();
        for cartella in &r.profilo.permessi_agente(r.config)?.cartelle_extra {
            argomenti.push("--add-dir".into());
            argomenti.push(cartella.to_string_lossy().into_owned());
        }
        let testo = self.chiama(TipoLavoro::Coordinatore, &argomenti, &prompt::coordina(r)?, r.dir_build)?;
        if testo.trim().is_empty() {
            return Err(Errore::nuovo("Il coordinatore non ha scritto nessuna guida."));
        }
        Ok(testo.trim().to_string())
    }

    fn pulisci(&mut self, r: &RichiestaPulizia) -> Esito<()> {
        self.chiama(TipoLavoro::Coordinatore, &argomenti_lavoro_agy(r.profilo, r.config)?, &prompt::pulisci(r)?, r.dir_build)
            .map(|_| ())
    }

    fn scrivi(&mut self, r: &RichiestaLavoro) -> Esito<()> {
        self.chiama(TipoLavoro::Codice, &argomenti_lavoro_agy(r.profilo, r.config)?, &prompt::scrivi(r)?, r.dir_build)
            .map(|_| ())
    }

    fn controlla(&mut self, r: &RichiestaLavoro) -> Esito<()> {
        self.chiama(TipoLavoro::Controlli, &argomenti_lavoro_agy(r.profilo, r.config)?, &prompt::controlla(r)?, r.dir_build)
            .map(|_| ())
    }

    fn archivia(&mut self, richiesta: &RichiestaArchivia) -> Esito<RispostaArchivia> {
        let mut cartelle: Vec<PathBuf> = Vec::new();
        for allegato in richiesta.allegati {
            if let Some(cartella) = allegato.parent() {
                if !cartelle.iter().any(|c| c == cartella) {
                    cartelle.push(cartella.to_path_buf());
                }
            }
        }
        for cartella in &richiesta.contesto.cartelle_extra {
            if !cartelle.contains(cartella) {
                cartelle.push(cartella.clone());
            }
        }
        let codice = richiesta.contesto.dir_build.as_deref();
        estrai_json(&self.chiedi_in(TipoLavoro::Chat, &prompt::archivia(richiesta), &cartelle, codice)?)
    }

    fn genera_roadmap(&mut self, r: &RichiestaRoadmap) -> Esito<RispostaRoadmap> {
        estrai_json(&self.chiedi(TipoLavoro::Coordinatore, &prompt::genera_roadmap(r), &[])?)
    }

    fn lavora_su_codice(&mut self, r: &RichiestaCodice) -> Esito<RispostaCodice> {
        fs::create_dir_all(r.dir_build)?;
        let mut argomenti = argomenti_lavoro_agy(r.profilo, r.config)?;
        for allegato in r.allegati {
            if let Some(cartella) = allegato.parent() {
                let s = cartella.to_string_lossy().into_owned();
                if !argomenti.contains(&s) {
                    argomenti.push("--add-dir".into());
                    argomenti.push(s);
                }
            }
        }
        let lavoro = if r.da_diff { TipoLavoro::Codice } else { TipoLavoro::Chat };
        // Anche dalla chat l'agente modifica e compila codice reale: concediamo l'attesa da lavoro su codice (60 min).
        let testo = self.chiama_con_attesa(
            lavoro,
            attesa_per(TipoLavoro::Codice),
            &argomenti,
            &prompt::lavora_su_codice(r)?,
            r.dir_build,
        )?;
        match estrai_json::<RispostaCodice>(&testo) {
            Ok(parsed)
                if !parsed.risposta.trim().is_empty()
                    || !parsed.riepilogo_codice.trim().is_empty()
                    || !parsed.valori.is_empty() =>
            {
                Ok(parsed)
            }
            _ => Ok(RispostaCodice {
                risposta: testo.trim().to_string(),
                riepilogo_codice: String::new(),
                valori: Vec::new(),
            }),
        }
    }

    fn sincronizza_spec(&mut self, r: &RichiestaSync) -> Esito<RispostaSync> {
        estrai_json(&self.chiedi(TipoLavoro::Riepilogo, &prompt::sincronizza_spec(r), &[])?)
    }

    fn analizza_codice(&mut self, r: &RichiestaAnalisiCodice) -> Esito<RispostaAnalisiCodice> {
        let extra = r.profilo.permessi_agente(r.config)?.cartelle_extra;
        estrai_json(&self.chiedi_in(TipoLavoro::Coordinatore, &prompt::analizza_codice(r), &extra, Some(r.dir_build))?)
    }
}

// ---------------------------------------------------------------- agente finto

/// Le chiamate ricevute dall'agente finto: i test le guardano per sapere cosa è stato ricostruito.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Chiamate {
    pub capisci: Vec<String>,
    pub scrivi: Vec<String>,
    pub controlla: Vec<String>,
    /// Quante volte è stato chiamato il coordinatore.
    pub coordina: u32,
    /// I ritocchi ricevuti a ogni pulizia del codice.
    pub pulisci: Vec<Vec<String>>,
    /// La guida ricevuta a ogni scrittura di codice.
    pub guide: Vec<String>,
}

/// Agente senza AI, prevedibile. Serve a provare il motore: cosa si ricostruisce,
/// cosa viene protetto, cosa succede quando i controlli non passano.
///
/// Nel testo di una pagina riconosce tre righe speciali:
/// - `valore <chiave> <numero>` propone un cursore
/// - `?? <domanda>` fa una domanda
/// - `FALLISCE` fa scrivere un controllo che non passa mai
///
/// In chat archivia le righe scritte come `dominio/pagina: testo`. Una riga senza indirizzo
/// va nella pagina aperta; se non ce n'è una, nell'ultima pagina toccata dalla conversazione;
/// se manca anche quella, negli appunti.
#[derive(Default)]
pub struct FintoAgente {
    pub chiamate: Arc<Mutex<Chiamate>>,
    /// Se impostato a (pagina, file): mentre scrive quella pagina rovina anche quel file.
    pub sabota: Option<(String, String)>,
    /// Se impostato a (pagina, guasto): dopo aver scritto il codice di quella pagina, qualcosa va storto.
    pub guasto: Option<(String, Guasto)>,
    /// L'interruttore che l'agente guarda mentre lavora: lo imposta la build.
    pub interruttore: Option<Interruttore>,
}

/// Cosa può andare storto, a comando, all'agente finto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Guasto {
    /// Qualcuno chiede di interrompere la build proprio in quel momento.
    Interruzione,
    /// L'agente si ferma con un errore.
    Errore,
}

impl FintoAgente {
    pub fn nuovo() -> Self {
        Self::default()
    }

    /// Con la variabile `PAGINE_FINTO_PAUSA_MS` l'agente finto aspetta un poco a ogni azione,
    /// come farebbe un modello vero: serve a vedere l'avanzamento della build.
    /// La pausa si può interrompere: l'agente finto guarda l'interruttore come farebbe quello vero.
    fn pausa(&self) -> Esito<()> {
        let fermato = || self.interruttore.as_ref().map(|i| i.richiesto()).unwrap_or(false);
        let ms = std::env::var("PAGINE_FINTO_PAUSA_MS").ok().and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
        let fine = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < fine && !fermato() {
            std::thread::sleep(Duration::from_millis(20));
        }
        if fermato() {
            return Err(Errore::nuovo(MESSAGGIO_INTERROTTO));
        }
        Ok(())
    }

    fn annota(&self, azione: impl FnOnce(&mut Chiamate)) {
        if let Ok(mut c) = self.chiamate.lock() {
            azione(&mut c);
        }
    }
}

impl Agente for FintoAgente {
    fn imposta_interruttore(&mut self, interruttore: Interruttore) {
        self.interruttore = Some(interruttore);
    }

    fn nome(&self) -> String {
        "finto".to_string()
    }

    fn capisci(&mut self, r: &RichiestaCapisci) -> Esito<RispostaCapisci> {
        self.annota(|c| c.capisci.push(r.pagina.id.clone()));
        self.pausa()?;
        let mut risposta = RispostaCapisci::default();
        for riga in r.pagina.testo.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let parole: Vec<&str> = riga.split_whitespace().collect();
            if parole.len() == 3 && parole[0] == "valore" {
                if let Ok(numero) = parole[2].parse::<f64>() {
                    risposta.valori.push(ValoreProposto {
                        chiave: parole[1].to_string(),
                        etichetta: parole[1].to_string(),
                        valore: Some(numero),
                        da: riga.to_string(),
                        ..Default::default()
                    });
                    continue;
                }
            }
            if riga == crate::chat::TITOLO_CHIARIMENTI {
                continue;
            }
            if let Some(domanda) = riga.strip_prefix("??") {
                // Una domanda che ha già la sua risposta tra i chiarimenti non viene rifatta.
                let domanda = domanda.trim();
                let risolta = r.pagina.testo.lines().any(|l| l.trim().starts_with(&format!("- {domanda} ")));
                if !risolta {
                    risposta.domande.push(domanda.to_string());
                }
            } else {
                risposta.punti.push(riga.to_string());
            }
        }
        Ok(risposta)
    }

    fn coordina(&mut self, r: &RichiestaCoordina) -> Esito<String> {
        self.annota(|c| c.coordina += 1);
        self.pausa()?;
        let mut testo = String::from("Guida finta.");
        for p in &r.progetto.pagine {
            testo.push_str(&format!("\n- {}{}", p.id, if p.documento { " (documento)" } else { "" }));
        }
        Ok(testo)
    }

    fn pulisci(&mut self, r: &RichiestaPulizia) -> Esito<()> {
        self.annota(|c| c.pulisci.push(r.ritocchi.iter().map(|x| x.cosa.clone()).collect()));
        self.pausa()
    }

    fn scrivi(&mut self, r: &RichiestaLavoro) -> Esito<()> {
        self.annota(|c| c.scrivi.push(r.pagina.id.clone()));
        self.annota(|c| c.guide.push(r.guida.to_string()));
        self.pausa()?;
        fs::create_dir_all(r.dir_build)?;
        fs::write(
            r.dir_build.join(format!("{}.txt", slug(&r.pagina.id))),
            format!("pagina: {}\ntentativo: {}\n\n{}\n", r.pagina.id, r.tentativo, r.pagina.testo),
        )?;
        if let Some((quando, file)) = &self.sabota {
            if quando == &r.pagina.id {
                fs::write(r.dir_build.join(file), "rovinato da un altro agente\n")?;
            }
        }
        if let Some((quando, guasto)) = &self.guasto {
            if quando == &r.pagina.id {
                return match guasto {
                    Guasto::Interruzione => {
                        if let Some(i) = &self.interruttore {
                            i.interrompi();
                        }
                        Err(Errore::nuovo(MESSAGGIO_INTERROTTO))
                    }
                    Guasto::Errore => Err(Errore::nuovo("L'agente finto si è guastato, come richiesto.")),
                };
            }
        }
        Ok(())
    }

    fn controlla(&mut self, r: &RichiestaLavoro) -> Esito<()> {
        self.annota(|c| c.controlla.push(r.pagina.id.clone()));
        self.pausa()?;
        let file = r.dir_build.join(r.file_controllo);
        if let Some(cartella) = file.parent() {
            fs::create_dir_all(cartella)?;
        }
        let esito = if r.pagina.testo.contains("FALLISCE") { "FALLISCE" } else { "ok" };
        fs::write(file, format!("controllo della pagina {}: {esito}\n", r.pagina.id))?;
        Ok(())
    }

    fn archivia(&mut self, r: &RichiestaArchivia) -> Esito<RispostaArchivia> {
        // Dove va una riga che non dice la pagina: prima la pagina aperta, poi il filo del discorso.
        let sottinteso = r
            .pagina_aperta
            .map(str::to_string)
            .or_else(|| {
                r.storia.iter().rev().filter(|v| !v.annullato).find_map(|v| v.modifiche.last().map(|m| m.pagina.clone()))
            })
            .unwrap_or_else(|| "generale/appunti".to_string());
        let mut modifiche = Vec::new();
        let mut domande = Vec::new();
        let mut inoltra = Vec::new();
        let mut dette: Vec<String> = Vec::new();
        for riga in r.messaggio.lines().map(str::trim).filter(|l| !l.is_empty()) {
            // Una riga che inizia con ?? fa fare all'agente finto una domanda, per provare le risposte.
            if let Some(domanda) = riga.strip_prefix("??") {
                domande.push(domanda.trim().to_string());
                continue;
            }
            // Una riga che inizia con ? è una domanda della persona: non si archivia, si risponde.
            // Nella chat di una pagina risponde la pagina; in quella generale `?dominio/pagina: domanda`
            // la gira alla pagina, e senza indirizzo risponde il coordinatore.
            // Una domanda girata dal coordinatore è sempre una domanda, anche senza il segno.
            if let Some(chiesto) = riga.strip_prefix('?').or(r.contesto.girata.then_some(riga)) {
                let chiesto = chiesto.trim();
                match (&r.contesto.scheda, r.pagina_aperta, chiesto.split_once(':')) {
                    (Some(scheda), Some(pagina), _) => {
                        let file = if scheda.file.is_empty() { "nessuno".to_string() } else { scheda.file.join(", ") };
                        dette.push(format!("Risposta di {pagina} a «{chiesto}»: stato {}; file: {file}.", scheda.stato));
                    }
                    (_, None, Some((pagina, domanda))) if pagina.contains('/') => {
                        inoltra.push(Inoltro { pagina: pagina.trim().to_string(), domanda: domanda.trim().to_string() });
                        dette.push(format!("Giro la domanda a {}.", pagina.trim()));
                    }
                    _ => dette.push(format!("Risposta del coordinatore a «{chiesto}»: pagine {}.", r.contesto.stati.len())),
                }
                continue;
            }

            // `-dominio/pagina` elimina una pagina; `=dominio/pagina: testo` la riscrive da capo.
            if let Some(pagina) = riga.strip_prefix('-').filter(|p| p.contains('/') && !p.contains(' ')) {
                modifiche.push(ModificaProposta { azione: "elimina".to_string(), pagina: pagina.to_string(), testo: String::new() });
                continue;
            }
            if let Some((pagina, testo)) = riga.strip_prefix('=').and_then(|r| r.split_once(':')) {
                modifiche.push(ModificaProposta {
                    azione: "riscrivi".to_string(),
                    pagina: pagina.trim().to_string(),
                    testo: testo.trim().replace(" / ", "\n"),
                });
                continue;
            }
            let diretta = riga.split_once(':').filter(|(indirizzo, testo)| {
                indirizzo.contains('/')
                    && !testo.trim().is_empty()
                    && indirizzo.chars().all(|c| c.is_alphanumeric() || matches!(c, '/' | '-' | '_'))
            });
            match diretta {
                Some((indirizzo, testo)) => {
                    modifiche.push(ModificaProposta { pagina: indirizzo.to_string(), testo: testo.trim().to_string(), ..Default::default() })
                }
                None => modifiche.push(ModificaProposta { pagina: sottinteso.clone(), testo: riga.to_string(), ..Default::default() }),
            }
        }
        let mut nomi: Vec<String> = Vec::new();
        for m in &modifiche {
            if !nomi.contains(&m.pagina) {
                nomi.push(m.pagina.clone());
            }
        }
        let mut risposta = if !dette.is_empty() {
            dette.join(" ")
        } else if nomi.is_empty() {
            "Ho una domanda.".to_string()
        } else {
            format!("Ho archiviato in: {}.", nomi.join(", "))
        };
        if !r.allegati.is_empty() {
            risposta.push_str(&format!(" Allegati ricevuti: {}.", r.allegati.len()));
        }
        Ok(RispostaArchivia { risposta, modifiche, domande, inoltra, ritocco: String::new() })
    }

    fn genera_roadmap(&mut self, r: &RichiestaRoadmap) -> Esito<RispostaRoadmap> {
        self.pausa()?;
        let mut milestone = Vec::new();
        let mut pagine_iniziali = Vec::new();
        let mut corrente_titolo = "Milestone 1: Fondamenta".to_string();
        let mut corrente_traguardi = Vec::new();
        let mut m_idx = 1usize;
        let mut t_idx = 1usize;

        for riga in r.gdd.lines().map(str::trim).filter(|l| !l.is_empty()) {
            if let Some(h) = riga.strip_prefix("## ").or_else(|| riga.strip_prefix("# ")) {
                if !corrente_traguardi.is_empty() {
                    milestone.push(Milestone {
                        id: format!("m{m_idx}"),
                        titolo: corrente_titolo.clone(),
                        descrizione: String::new(),
                        traguardi: std::mem::take(&mut corrente_traguardi),
                    });
                    m_idx += 1;
                }
                corrente_titolo = h.trim().to_string();
            } else if let Some(voce) = riga.strip_prefix("- ").or_else(|| riga.strip_prefix("* ")) {
                let titolo = voce.trim().to_string();
                let nome = slug(&titolo).chars().take(24).collect::<String>();
                let dom = slug(&corrente_titolo).chars().take(16).collect::<String>();
                let pagina = format!("{}/{}", if dom.is_empty() { "gioco" } else { &dom }, if nome.is_empty() { "voce" } else { &nome });
                corrente_traguardi.push(crate::roadmap::Traguardo {
                    id: format!("t{t_idx}"),
                    titolo: titolo.clone(),
                    descrizione: format!("Implementa: {titolo}"),
                    stato: crate::roadmap::StatoTraguardo::DaFare,
                    pagine: vec![pagina.clone()],
                    extra: false,
                });
                pagine_iniziali.push(PaginaIniziale {
                    pagina,
                    testo: format!("{titolo}\n(Pianificato dal GDD)"),
                });
                t_idx += 1;
            }
        }
        if !corrente_traguardi.is_empty() {
            milestone.push(Milestone {
                id: format!("m{m_idx}"),
                titolo: corrente_titolo,
                descrizione: String::new(),
                traguardi: corrente_traguardi,
            });
        }
        if milestone.is_empty() {
            milestone.push(Milestone {
                id: "m1".to_string(),
                titolo: "Milestone 1: Prototipo iniziale".to_string(),
                descrizione: "Prima versione giocabile dal GDD.".to_string(),
                traguardi: vec![crate::roadmap::Traguardo {
                    id: "t1".to_string(),
                    titolo: "Loop principale".to_string(),
                    descrizione: r.gdd.lines().next().unwrap_or("Prototipo base").to_string(),
                    stato: crate::roadmap::StatoTraguardo::DaFare,
                    pagine: vec!["gioco/loop".to_string()],
                    extra: false,
                }],
            });
        }
        Ok(RispostaRoadmap { milestone, pagine_iniziali })
    }

    fn lavora_su_codice(&mut self, r: &RichiestaCodice) -> Esito<RispostaCodice> {
        self.pausa()?;
        fs::create_dir_all(r.dir_build)?;
        let nome_file = if r.da_diff {
            "diff_applicato.txt".to_string()
        } else if let Some(t) = r.traguardo {
            format!("{}.txt", slug(&t.id))
        } else if let Some(p) = r.pagina_aperta {
            format!("{}.txt", slug(p))
        } else {
            "gioco.txt".to_string()
        };
        let contenuto = if let Some(diff) = r.diff_pagine {
            format!("Applicato diff manuale:\n{diff}\n")
        } else {
            format!("Implementato da chat:\n{}\n", r.richiesta)
        };
        fs::write(r.dir_build.join(&nome_file), &contenuto)?;
        Ok(RispostaCodice {
            risposta: if r.da_diff {
                format!("Ho applicato le modifiche delle pagine al codice ({nome_file}).")
            } else {
                format!("Fatto! Ho aggiornato il codice ({nome_file}) in base alla tua richiesta.")
            },
            riepilogo_codice: format!("Aggiornato {nome_file}"),
            valori: Vec::new(),
        })
    }

    fn sincronizza_spec(&mut self, r: &RichiestaSync) -> Esito<RispostaSync> {
        self.pausa()?;
        let mut modifiche = Vec::new();
        let mut roadmap = Vec::new();

        if let Some(t) = r.traguardo {
            let pagina = t.pagine.first().cloned().unwrap_or_else(|| format!("gioco/{}", slug(&t.titolo)));
            modifiche.push(ModificaProposta {
                azione: "aggiungi".to_string(),
                pagina: pagina.clone(),
                testo: format!("Aggiornato in base a: {}", r.richiesta_utente.lines().next().unwrap_or("")),
            });
            roadmap.push(AggiornamentoRoadmap {
                id: t.id.clone(),
                stato: "completato".to_string(),
                titolo: t.titolo.clone(),
                descrizione: t.descrizione.clone(),
                pagine: vec![pagina],
            });
        } else if let Some((ind, testo)) = r
            .richiesta_utente
            .split_once(':')
            .filter(|(a, b)| a.contains('/') && !b.trim().is_empty() && a.len() < 40)
        {
            modifiche.push(ModificaProposta {
                azione: "aggiungi".to_string(),
                pagina: ind.trim().to_string(),
                testo: testo.trim().to_string(),
            });
        } else if !r.file_toccati.is_empty() {
            // Se non era una richiesta su un traguardo né un diff puro, annota nella prima pagina o in generale/gioco
            if !r.richiesta_utente.starts_with("Applica al codice") {
                let target = r
                    .progetto
                    .pagine
                    .iter()
                    .find(|p| !p.documento)
                    .map(|p| p.id.clone())
                    .unwrap_or_else(|| "gioco/panoramica".to_string());
                modifiche.push(ModificaProposta {
                    azione: "aggiungi".to_string(),
                    pagina: target,
                    testo: r.richiesta_utente.trim().to_string(),
                });
            }
        }
        Ok(RispostaSync { modifiche, valori: Vec::new(), roadmap })
    }

    fn analizza_codice(&mut self, r: &RichiestaAnalisiCodice) -> Esito<RispostaAnalisiCodice> {
        self.pausa()?;
        let mut pagine = Vec::new();
        let mut nomi_file_lower = Vec::new();
        for riga in r.albero_codice.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let percorso = riga.trim_start_matches("- ").split(" (").next().unwrap_or("").trim();
            if percorso.is_empty() || percorso.ends_with("Cargo.toml") || percorso.ends_with("package.json") {
                continue;
            }
            nomi_file_lower.push(percorso.to_lowercase());
            let senza_est = percorso.rsplit_once('.').map(|(a, _)| a).unwrap_or(percorso);
            let parti: Vec<&str> = senza_est.split('/').filter(|p| !p.is_empty() && *p != "src").collect();
            let (dom, nome) = match parti.as_slice() {
                [] => continue,
                [solo] => ("gioco".to_string(), slug(solo)),
                [primo, .., ultimo] => (slug(primo), slug(ultimo)),
            };
            if dom.is_empty() || nome.is_empty() || matches!(nome.as_str(), "mod" | "lib" | "main" | "index") {
                continue;
            }
            let id = format!("{dom}/{nome}");
            if !pagine.iter().any(|p: &PaginaIniziale| p.pagina == id) {
                pagine.push(PaginaIniziale {
                    pagina: id,
                    testo: format!("Funzionalità estratta dal codice esistente ({percorso})."),
                });
            }
        }
        if pagine.is_empty() {
            pagine.push(PaginaIniziale {
                pagina: "gioco/panoramica".to_string(),
                testo: "Panoramica del progetto estratta dal codice esistente.".to_string(),
            });
        }

        let milestone = if let Some(gdd) = r.gdd.filter(|g| !g.trim().is_empty()) {
            let mut rm = self.genera_roadmap(&RichiestaRoadmap {
                gdd,
                progetto: r.progetto,
                roadmap_precedente: r.roadmap_precedente,
            })?;
            // Segna come completati i traguardi le cui parole chiave compaiono già nei file di codice.
            for ms in &mut rm.milestone {
                for tr in &mut ms.traguardi {
                    let parole: Vec<String> = tr
                        .titolo
                        .split(|c: char| !c.is_alphanumeric())
                        .filter(|w| w.len() >= 4)
                        .map(|w| w.to_lowercase())
                        .collect();
                    let trovato = parole.iter().any(|w| nomi_file_lower.iter().any(|f| f.contains(w)));
                    if trovato {
                        tr.stato = crate::roadmap::StatoTraguardo::Completato;
                    }
                }
            }
            rm.milestone
        } else {
            let traguardi = pagine
                .iter()
                .enumerate()
                .map(|(i, p)| crate::roadmap::Traguardo {
                    id: format!("t{}", i + 1),
                    titolo: p.pagina.replace('/', " · "),
                    descrizione: p.testo.clone(),
                    stato: crate::roadmap::StatoTraguardo::Completato,
                    pagine: vec![p.pagina.clone()],
                    extra: false,
                })
                .collect();
            vec![Milestone {
                id: "m1".to_string(),
                titolo: "Già implementato nel codice".to_string(),
                descrizione: "Sistemi rilevati durante l'importazione del codebase esistente.".to_string(),
                traguardi,
            }]
        };

        Ok(RispostaAnalisiCodice {
            riepilogo: format!("Estratte {} pagine dal codice esistente.", pagine.len()),
            pagine,
            valori: Vec::new(),
            milestone,
        })
    }
}

/// Crea l'agente indicato; se `tipo` manca, quello scritto nel progetto.
pub fn crea_agente(config: &Config, tipo: Option<&str>, modello: Option<&str>) -> Esito<Box<dyn Agente>> {
    let da_config = config.agente.clone().unwrap_or_default();
    let scelto = tipo.map(str::to_string).or(da_config.tipo.clone()).unwrap_or_else(|| "claude".to_string());
    match scelto.as_str() {
        "finto" => Ok(Box::new(FintoAgente::nuovo())),
        "claude" => Ok(Box::new(ClaudeAgente {
            comando: da_config.comando.clone().unwrap_or_else(|| "claude".to_string()),
            config: da_config,
            modello_forzato: modello.map(str::to_string),
            interruttore: None,
        })),
        "agy" | "antigravity" | "gemini" => Ok(Box::new(AgyAgente {
            comando: da_config.comando.clone().unwrap_or_else(|| "agy".to_string()),
            config: da_config,
            modello_forzato: modello.map(str::to_string),
            interruttore: None,
            osservatore: None,
        })),
        altro => Err(Errore(format!(
            "Agente sconosciuto: \"{altro}\". Quelli disponibili sono: agy, claude, finto."
        ))),
    }
}
