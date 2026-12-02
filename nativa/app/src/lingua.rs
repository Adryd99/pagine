//! La lingua dell'interfaccia: italiano (quella di partenza) oppure inglese.
//!
//! I testi fissi restano scritti in italiano nel codice e passano da [`t`], che in inglese
//! li cerca nella tabella qui sotto. Le frasi costruite con `format!` si scelgono sul posto
//! con [`inglese`]. Ciò che arriva dal motore (passi della build, stati, motivi) si traduce qui,
//! senza toccare il motore.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;

use pagine_motore::blocco::{Stato, ID_INSIEME};
use pagine_motore::build::{Evento, Passo, TENTATIVI_MASSIMI};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Lingua {
    #[default]
    Italiano,
    Inglese,
}

/// La lingua attuale, una per tutto il processo: 0 italiano, 1 inglese.
static ATTUALE: AtomicU8 = AtomicU8::new(0);

pub fn imposta(lingua: Lingua) {
    ATTUALE.store(if lingua == Lingua::Inglese { 1 } else { 0 }, Ordering::Relaxed);
}

#[allow(dead_code)]
pub fn attuale() -> Lingua {
    if ATTUALE.load(Ordering::Relaxed) == 1 {
        Lingua::Inglese
    } else {
        Lingua::Italiano
    }
}

pub fn inglese() -> bool {
    ATTUALE.load(Ordering::Relaxed) == 1
}

fn indice() -> &'static HashMap<&'static str, &'static str> {
    static INDICE: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    INDICE.get_or_init(|| TABELLA.iter().copied().collect())
}

/// Il testo nella lingua attuale. Se in tabella manca, resta quello italiano.
pub fn t(it: &'static str) -> &'static str {
    if inglese() {
        indice().get(it).copied().unwrap_or(it)
    } else {
        it
    }
}

/// Come [`t`], per i testi che non sono fissi nel codice (per esempio quelli che arrivano dal motore).
pub fn t_dinamico(it: &str) -> String {
    if inglese() {
        indice().get(it).copied().unwrap_or(it).to_string()
    } else {
        it.to_string()
    }
}

/// Per le parole che in inglese cambiano secondo il contesto (per esempio «Annulla»):
/// la traduzione si dà sul posto.
pub fn scegli(it: &'static str, en: &'static str) -> &'static str {
    if inglese() {
        en
    } else {
        it
    }
}

/// Singolare o plurale di una parola inglese, secondo il numero.
pub fn plurale(quanti: usize, uno: &'static str, molti: &'static str) -> &'static str {
    if quanti == 1 {
        uno
    } else {
        molti
    }
}

// ---------------------------------------------------------------- testi del motore

/// Il nome di uno stato, in minuscolo, come lo mostrano legenda e suggerimenti.
pub fn nome_stato(stato: Stato) -> &'static str {
    t(stato.nome())
}

/// Il motivo di uno stato, come lo restituisce `stato_pagina`.
pub fn motivo_stato(motivo: &str) -> String {
    if !inglese() {
        return motivo.to_string();
    }
    let tentativi = motivo.strip_prefix("i controlli non passano dopo ").and_then(|resto| resto.strip_suffix(" tentativi"));
    match tentativi {
        Some(n) => format!("the checks still fail after {n} attempts"),
        None => t_dinamico(motivo),
    }
}

/// Un avviso scritto dalla build nel resoconto.
pub fn avviso_build(avviso: &str) -> String {
    if !inglese() {
        return avviso.to_string();
    }
    let file = avviso.strip_prefix("L'agente ha provato a modificare ").and_then(|resto| resto.strip_suffix(": rimesso com'era."));
    match file {
        Some(file) => format!("The agent tried to change {file}: put back as it was."),
        None => avviso.to_string(),
    }
}

/// Cosa sta succedendo in un passo della build, a parole.
pub fn descrizione_passo(passo: Passo, tentativo: u32) -> String {
    if !inglese() {
        return passo.descrizione(tentativo);
    }
    match passo {
        Passo::Lettura => "Reading the page and its relations".to_string(),
        Passo::Riepilogo => "The agent reads the page and writes what it understood".to_string(),
        Passo::Codice if tentativo > 1 => {
            format!("The agent fixes the code (attempt {tentativo} of {TENTATIVI_MASSIMI})")
        }
        Passo::Codice => "The agent writes the code".to_string(),
        Passo::ScritturaControlli => "A second agent writes the checks".to_string(),
        Passo::Controlli => "Running the checks".to_string(),
    }
}

/// La riga da scrivere nell'elenco dei passi della build, se l'evento ne merita una.
/// Le righe libere del motore restano come sono.
pub fn riga_evento(evento: &Evento) -> Option<String> {
    if !inglese() {
        return evento.riga();
    }
    match evento {
        Evento::Riga(testo) => Some(testo.clone()),
        Evento::Piano { pagine } => Some(format!("Pages to build: {}", pagine.len())),
        Evento::Passo { pagina, passo, tentativo, .. } => {
            Some(format!("{pagina}: {}", descrizione_passo(*passo, *tentativo).to_lowercase()))
        }
        Evento::Fatta { .. } => None,
        Evento::Coordinamento => Some("The coordinator reads the whole project and writes the shared guide".to_string()),
        Evento::GuidaPronta => Some("Shared guide ready".to_string()),
        Evento::Aggiunte { pagine } if pagine.len() == 1 && pagine[0] == ID_INSIEME => {
            Some("All pages are built: the coordinator assembles the game".to_string())
        }
        Evento::Aggiunte { pagine } => Some(format!("Resuming {}: you answered or confirmed in the meantime.", pagine.join(", "))),
        Evento::Interrotta => Some("Build stopped: anything half done was removed.".to_string()),
    }
}

// ---------------------------------------------------------------- tabella

/// Tutti i testi fissi: (italiano, inglese). La chiave è il testo italiano, esatto.
static TABELLA: &[(&str, &str)] = &[
    // --- benvenuto e finestre (main.rs)
    ("Descrivi il software a parole. Gli agenti lo trasformano in codice.", "Describe your software in words. The agents turn it into code."),
    ("Nuovo progetto", "New project"),
    ("Apri un progetto…", "Open a project…"),
    ("Apri un progetto", "Open a project"),
    ("Scegli o crea la cartella del nuovo progetto", "Choose or create the folder for the new project"),
    ("Dove si trova Ferro?", "Where is Ferro?"),
    ("PROGETTI RECENTI", "RECENT PROJECTS"),
    ("Ancora nessun progetto aperto.", "No projects opened yet."),
    ("Con quale motore di gioco?", "Which game engine?"),
    ("Il tuo engine in Rust. Ti chiederò dove si trova.", "Your Rust engine. I will ask you where it is."),
    ("Per prove veloci senza engine. Richiede Node installato.", "For quick experiments without an engine. Requires Node to be installed."),
    ("Nessun linguaggio e nessun modello: per provare l'app.", "No language and no model: just to try the app."),
    ("Prova", "Trial"),
    ("Annulla", "Cancel"),
    ("Eliminare la pagina?", "Delete the page?"),
    ("Alla prossima build verrà cancellato anche il suo codice.", "Its code will be deleted too at the next build."),
    ("Elimina", "Delete"),
    ("Chiudi", "Close"),
    // --- striscia e albero (albero.rs)
    ("Progetto", "Project"),
    ("Mappa", "Map"),
    ("Valori", "Values"),
    ("Build: il codice prodotto", "Build: the generated code"),
    ("Passa al tema chiaro", "Switch to the light theme"),
    ("Passa al tema scuro", "Switch to the dark theme"),
    ("Chiudi il progetto", "Close the project"),
    ("Impostazioni dell'agente", "Agent settings"),
    ("Nuova pagina", "New page"),
    ("dominio/nome, es. armi/spada", "domain/name, e.g. weapons/sword"),
    ("Invio per creare, Esc per annullare.", "Enter to create, Esc to cancel."),
    ("Ancora nessuna pagina. Scrivi nella chat, oppure usa il + qui sopra.", "No pages yet. Write in the chat, or use the + above."),
    ("relazioni", "relations"),
    ("Il nome deve essere dominio-dominio", "The name must be domain-domain"),
    // --- stati delle pagine (motore: Stato::nome, e i chip di pezzi.rs)
    ("scritta", "written"),
    ("costruita", "built"),
    ("provata", "tested"),
    ("da rivedere", "needs review"),
    ("documento", "document"),
    ("Scritta", "Written"),
    ("Costruita", "Built"),
    ("Provata", "Tested"),
    ("Da rivedere", "Needs review"),
    ("Documento", "Document"),
    // --- motivi degli stati (motore: stato_pagina)
    ("si legge, non diventa codice", "it is read, it does not become code"),
    ("il codice non esiste ancora", "the code does not exist yet"),
    ("il testo è cambiato dall'ultima build", "the text has changed since the last build"),
    ("una relazione del suo dominio è cambiata dall'ultima build", "a relation of its domain has changed since the last build"),
    ("controlli scritti ma non eseguiti", "checks written but not run"),
    // --- nomi dei motori di gioco (motore: profili)
    ("Prova (nessun linguaggio)", "Trial (no language)"),
    // --- barra della build (barra.rs)
    ("il gioco intero (coordinatore)", "the whole game (coordinator)"),
    ("Coordinatore", "Coordinator"),
    ("Preparo la build…", "Preparing the build…"),
    ("prima delle pagine", "before the pages"),
    ("Stima dalla durata media delle pagine già costruite in questa build.", "Estimated from the average time of the pages already built in this build."),
    ("Il coordinatore legge tutto il progetto e scrive la guida comune", "The coordinator reads the whole project and writes the shared guide"),
    ("Controllo cosa è cambiato", "Checking what changed"),
    ("Passo alla pagina successiva", "Moving on to the next page"),
    ("La tua risposta…", "Your answer…"),
    ("Invia le risposte", "Send answers"),
    ("Prima salva le modifiche al testo di questa pagina.", "Save the changes to this page's text first."),
    ("La build riprende questa pagina da sola, dopo le altre.", "The build will pick this page up again by itself, after the others."),
    ("ripresa", "resumed"),
    ("domande", "questions"),
    ("    Risposta ricevuta: la riprendo appena finisco le altre.", "    Answer received: I will pick it up again as soon as the others are done."),
    ("da confermare", "to confirm"),
    ("Ho capito che:", "What I understood:"),
    ("Conferma", "Confirm"),
    ("    Confermata: la riprendo appena finisco le altre.", "    Confirmed: I will pick it up again as soon as the others are done."),
    ("in attesa", "waiting"),
    ("in corso", "in progress"),
    ("non riuscita", "failed"),
    ("Build in corso", "Build in progress"),
    ("🔨 Costruisci 1 pagina", "🔨 Build 1 page"),
    ("🔨 Metti insieme il gioco", "🔨 Assemble the game"),
    ("Tutto aggiornato", "Up to date"),
    ("Interrompo…", "Stopping…"),
    ("Interrompi", "Stop"),
    ("Ferma la build. Le pagine già finite restano costruite; quella in corso viene tolta.", "Stops the build. Pages already finished stay built; the one in progress is removed."),
    ("conferma da solo i riepiloghi", "confirm summaries automatically"),
    ("Se spento, la build aspetta che tu confermi ogni riepilogo.", "When off, the build waits for you to confirm each summary."),
    ("Nascondi i dettagli", "Hide details"),
    ("Mostra i dettagli", "Show details"),
    ("Nascondi", "Hide"),
    ("Ultima build", "Last build"),
    (
        "Build interrotta. Le pagine già finite restano costruite; quella in corso è stata tolta. Puoi riprendere quando vuoi.",
        "Build stopped. Pages already finished stay built; the one in progress was removed. You can resume whenever you like.",
    ),
    ("Niente da ricostruire.", "Nothing to rebuild."),
    ("controlli passati", "checks passed"),
    ("ATTESA", "WAITING"),
    ("aspetta che tu confermi il riepilogo", "waiting for you to confirm the summary"),
    ("DOMANDE", "QUESTIONS"),
    ("ha domande: apri la pagina e rispondi", "has questions: open the page and answer"),
    ("Guida del coordinatore", "Coordinator's guide"),
    ("Guida del coordinatore (da rifare alla prossima build)", "Coordinator's guide (to be redone at the next build)"),
    (
        "Il coordinatore legge tutto il progetto, documenti compresi, e scrive questa guida. Ogni agente la riceve insieme alla sua pagina.",
        "The coordinator reads the whole project, documents included, and writes this guide. Every agent receives it along with its page.",
    ),
    ("Passi della build", "Build steps"),
    // --- chat (chat.rs)
    ("Allegato", "Attachment"),
    ("Nessuna risposta.", "No reply."),
    ("girata a", "forwarded to"),
    ("Apri la pagina: lì puoi continuare il discorso con il suo responsabile.", "Open the page: there you can carry on the conversation with its owner."),
    ("creata", "created"),
    ("aggiornata", "updated"),
    ("Da chiarire", "To clarify"),
    ("Rispondi", "Reply"),
    ("Annullato", "Undone"),
    ("togli", "remove"),
    ("coordinatore", "coordinator"),
    (
        "Qui parli con il coordinatore, che vede tutto il progetto. Chiedigli a che punto siamo o come stanno insieme le parti: le domande sui dettagli le gira alla pagina responsabile. Se gli dici cosa vuoi costruire, lo scrive nella pagina giusta.",
        "Here you talk to the coordinator, who sees the whole project. Ask where things stand or how the parts fit together: questions about details are forwarded to the page in charge. If you say what you want to build, it gets written into the right page.",
    ),
    (
        "Agente finto: non capisce il linguaggio. Per scrivere usa dominio/pagina: testo. Per chiedere comincia con ?, e al coordinatore ?dominio/pagina: domanda.",
        "Fake agent: it does not understand language. To write, use domain/page: text. To ask, start with ?, and to the coordinator ?domain/page: question.",
    ),
    ("Ci penso…", "Thinking…"),
    ("Il coordinatore ci pensa…", "The coordinator is thinking…"),
    ("Chiedi o scrivi cosa vuoi, con parole tue…", "Ask or write what you want, in your own words…"),
    ("Allega", "Attach"),
    ("Scegli uno o più file. Puoi anche trascinarli sulla finestra.", "Choose one or more files. You can also drag them onto the window."),
    ("Allega file", "Attach files"),
    ("Invio per mandare", "Enter to send"),
    ("Maiusc+Invio per andare a capo", "Shift+Enter for a new line"),
    ("Invia", "Send"),
    // --- sezione Build (codice.rs)
    ("motore delle pagine", "pages engine"),
    ("di codice", "code"),
    ("di controlli", "checks"),
    ("del motore", "engine"),
    ("altri", "other"),
    (
        "Il codice prodotto dalle pagine. Qui è in sola lettura: per cambiarlo si cambia la pagina.",
        "The code generated from the pages. It is read-only here: to change it, change the page.",
    ),
    ("Non c'è ancora codice.", "No code yet."),
    ("Avvia una build: i file compariranno qui, ognuno con la pagina che lo ha prodotto.", "Start a build: the files will appear here, each with the page that produced it."),
    ("codice di una pagina", "a page's code"),
    ("controlli", "checks"),
    ("motore", "engine"),
    ("Scegli un file a sinistra per vederne il contenuto.", "Choose a file on the left to see its contents."),
    ("codice", "code"),
    ("scritto per la pagina", "written for the page"),
    ("verificano la pagina", "they verify the page"),
    ("scritto dal motore delle pagine: collega i moduli e porta i cursori", "written by the pages engine: it wires the modules together and carries the sliders"),
    ("nessuna pagina lo ha prodotto", "not produced by any page"),
    // --- impostazioni dell'agente (impostazioni.rs, e motore: TipoLavoro::nome)
    ("Basso", "Low"),
    ("Medio", "Medium"),
    ("Alto", "High"),
    ("Molto alto", "Very high"),
    ("Massimo", "Maximum"),
    ("Altro", "Other"),
    ("Altro…", "Other…"),
    ("nome completo del modello", "full model name"),
    ("Quale modello di Claude Code usare, e quanto deve impegnarsi.", "Which Claude Code model to use, and how much effort it should put in."),
    (
        "Questo progetto usa l'agente finto, che non chiama nessun modello: qui le scelte non hanno effetto.",
        "This project uses the fake agent, which calls no model: the choices here have no effect.",
    ),
    ("Modello", "Model"),
    ("Impegno", "Effort"),
    ("In generale", "In general"),
    ("Predefinito", "Default"),
    ("Come in generale", "Same as general"),
    ("Salva", "Save"),
    ("«Predefinito» lascia decidere a Claude Code. Le scelte valgono dal prossimo lavoro.", "“Default” lets Claude Code decide. The choices apply from the next job."),
    (
        "Un'idea: un modello veloce a impegno basso per la chat, uno forte a impegno alto per il codice.",
        "A suggestion: a fast model at low effort for the chat, a strong one at high effort for the code.",
    ),
    ("Riepilogo «ho capito che»", "“What I understood” summary"),
    ("Coordinatore (guida comune)", "Coordinator (shared guide)"),
    ("Scrittura del codice", "Writing the code"),
    ("Scrittura dei controlli", "Writing the checks"),
    // --- mappa e valori (mappa.rs)
    ("Mappa del progetto", "Project map"),
    (" Tutto è aggiornato.", " Everything is up to date."),
    ("Il progetto è vuoto.", "The project is empty."),
    ("Scrivi nella chat cosa vuoi costruire: le pagine nasceranno da lì.", "Write in the chat what you want to build: the pages will come from there."),
    ("Tutti i numeri del progetto. Cambiarli non ricostruisce nessuna pagina.", "All the numbers of the project. Changing them does not rebuild any page."),
    (
        "Ancora nessun cursore. Nascono da soli quando l'agente legge una pagina e ne scrive il riepilogo.",
        "No sliders yet. They appear by themselves when the agent reads a page and writes its summary.",
    ),
    // --- pagina (pagina.rs)
    ("L'ho provata", "I tested it"),
    ("Torna pagina di gioco", "Make it a game page again"),
    ("È un documento", "It's a document"),
    ("Questa pagina tornerà a essere costruita come codice.", "This page will be built as code again."),
    (
        "Un documento (visione, stile, appunti) si legge ma non diventa codice: la build lo salta.",
        "A document (vision, style, notes) is read but does not become code: the build skips it.",
    ),
    ("Costruisci questa pagina", "Build this page"),
    ("Costruisce solo questa pagina, lasciando le altre come sono.", "Builds only this page, leaving the others as they are."),
    ("Pagina nuova: scrivi e salva.", "New page: write and save."),
    ("Relazione. La leggono gli agenti dei due domini.", "Relation. The agents of both domains read it."),
    (
        "Il testo è cambiato: la build rifarà il riepilogo quando riprende questa pagina.",
        "The text has changed: the build will redo the summary when it picks this page up again.",
    ),
    ("Il testo è cambiato: il riepilogo va rifatto.", "The text has changed: the summary must be redone."),
    ("L'agente legge la pagina e dice a parole cosa costruirà.", "The agent reads the page and says in words what it will build."),
    ("Ho capito che", "What I understood"),
    ("Leggo la pagina…", "Reading the page…"),
    ("Chiedi cosa ha capito", "Ask what it understood"),
    ("Ci sono domande: rispondi qui sotto, e il riepilogo viene rifatto.", "There are questions: answer below, and the summary will be redone."),
    ("Confermato da te. Resta fisso finché non cambi il testo.", "Confirmed by you. It stays fixed until you change the text."),
    ("Leggi i punti: se vanno bene, conferma.", "Read the points: if they look right, confirm."),
    ("Confermato", "Confirmed"),
    ("Rifai", "Redo"),
    ("Domande", "Questions"),
    ("Prima salva le modifiche al testo.", "Save the changes to the text first."),
    ("Finiscono nella pagina, sotto «Chiarimenti».", "They are saved in the page, under “Chiarimenti” (clarifications)."),
    ("Aspetto.", "Appearance."),
    ("Carattere.", "Character."),
    ("Descrivi a parole cosa deve fare, come lo diresti in chat.", "Describe in words what it should do, as you would say it in chat."),
    ("Modifiche non salvate. Ctrl+S per salvare.", "Unsaved changes. Ctrl+S to save."),
    ("Scrivi il testo della pagina.", "Write the page's text."),
    ("Salvata.", "Saved."),
    ("Questa pagina si legge, ma non diventa codice: la build la salta.", "This page is read, but does not become code: the build skips it."),
    (
        "Usala per visione, stile, appunti e tutto ciò che descrive il progetto senza essere una parte da costruire.",
        "Use it for vision, style, notes and anything that describes the project without being a part to build.",
    ),
    ("L'ultima build di questa pagina non è riuscita", "The last build of this page failed"),
    ("Cursori", "Sliders"),
    ("I numeri di questa pagina. Cambiarli non ricostruisce nulla.", "The numbers of this page. Changing them does not rebuild anything."),
    ("Nessun cursore. Nascono da soli quando l'agente legge la pagina.", "No sliders. They appear by themselves when the agent reads the page."),
    ("Relazioni", "Relations"),
    ("Le pagine che collegano questo dominio agli altri.", "The pages that link this domain to the others."),
    ("Codice prodotto", "Generated code"),
    ("Scritto dagli agenti. Non serve aprirlo.", "Written by the agents. No need to open it."),
];

#[cfg(test)]
mod prove {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn tabella_senza_doppioni_e_senza_vuoti() {
        let mut viste = BTreeSet::new();
        for (it, en) in TABELLA {
            assert!(viste.insert(*it), "chiave italiana ripetuta: {it:?}");
            assert!(!it.trim().is_empty(), "chiave italiana vuota");
            assert!(!en.trim().is_empty(), "traduzione vuota per {it:?}");
        }
    }

    /// I letterali passati a `t("…")` in un file sorgente.
    fn chiavi_usate(sorgente: &str) -> Vec<String> {
        let mut chiavi = Vec::new();
        let mut resto = sorgente;
        while let Some(dove) = resto.find("t(\"") {
            let prima = resto[..dove].chars().next_back();
            let dopo = &resto[dove + 3..];
            resto = dopo;
            // `hint_text("…")` e simili non sono chiamate a `t`.
            if prima.map(|c| c.is_alphanumeric() || c == '_').unwrap_or(false) {
                continue;
            }
            let mut chiave = String::new();
            let mut caratteri = dopo.chars();
            while let Some(c) = caratteri.next() {
                match c {
                    '"' => break,
                    '\\' => match caratteri.next() {
                        Some('n') => chiave.push('\n'),
                        Some(altro) => chiave.push(altro),
                        None => break,
                    },
                    _ => chiave.push(c),
                }
            }
            chiavi.push(chiave);
        }
        chiavi
    }

    /// Ogni testo passato a `t` nelle viste deve avere la sua traduzione.
    #[test]
    fn ogni_testo_usato_ha_la_traduzione() {
        let sorgenti = [
            ("albero.rs", include_str!("albero.rs")),
            ("barra.rs", include_str!("barra.rs")),
            ("chat.rs", include_str!("chat.rs")),
            ("codice.rs", include_str!("codice.rs")),
            ("impostazioni.rs", include_str!("impostazioni.rs")),
            ("main.rs", include_str!("main.rs")),
            ("mappa.rs", include_str!("mappa.rs")),
            ("pagina.rs", include_str!("pagina.rs")),
            ("pezzi.rs", include_str!("pezzi.rs")),
            ("stato.rs", include_str!("stato.rs")),
        ];
        let mut trovate = 0;
        for (nome, sorgente) in sorgenti {
            for chiave in chiavi_usate(sorgente) {
                trovate += 1;
                assert!(indice().contains_key(chiave.as_str()), "{nome}: manca la traduzione di {chiave:?}");
            }
        }
        assert!(trovate > 100, "il controllo non ha trovato i testi: {trovate}");
    }

    /// I testi fissi del motore che l'app mostra devono essere in tabella con le parole esatte del motore.
    #[test]
    fn i_testi_del_motore_hanno_la_traduzione() {
        use pagine_motore::agenti::TipoLavoro;
        for stato in [Stato::Scritta, Stato::Costruita, Stato::Provata, Stato::DaRivedere, Stato::Documento] {
            assert!(indice().contains_key(stato.nome()), "manca lo stato {:?}", stato.nome());
        }
        for lavoro in TipoLavoro::TUTTI {
            // «Chat» è uguale nelle due lingue.
            assert!(lavoro.nome() == "Chat" || indice().contains_key(lavoro.nome()), "manca il lavoro {:?}", lavoro.nome());
        }
    }
}
