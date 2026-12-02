//! Lo stato dell'app: il progetto aperto, cosa è selezionato, e i lavori lunghi
//! (build, riepilogo, chat) che girano in un filo separato per non bloccare la finestra.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

use eframe::egui;
use pagine_motore::agenti::{crea_agente, Interruttore, TipoLavoro};
use pagine_motore::blocco::{allinea_spostamenti, leggi_blocco, leggi_riepilogo, piano, scrivi_blocco, stato_pagina, Blocco, Riepilogo, Stato};
use pagine_motore::build::{self, EsitoBreve, Evento, Passo, Resoconto, Struttura};
use pagine_motore::chat::{self, VoceChat};
use pagine_motore::guida::{impronta_progetto, leggi_guida};
use pagine_motore::profili::profilo_di;
use pagine_motore::progetto::{
    self, carica_progetto, leggi_config, leggi_valori, scrivi_config, ConfigAgente, Progetto, SceltaLavoro, Valori,
};
use pagine_motore::{Errore, Esito};

/// La casella in cui si risponde alla domanda numero `indice` del riepilogo di una pagina.
pub fn chiave_risposta_pagina(id: &str, indice: usize) -> String {
    format!("pagina:{id}:{indice}")
}

/// La casella in cui si risponde alla domanda numero `indice` di un messaggio della chat.
pub fn chiave_risposta_chat(id_messaggio: &str, indice: usize) -> String {
    format!("chat:{id_messaggio}:{indice}")
}

/// Tutto ciò che l'interfaccia mostra di un progetto, letto dal disco in un colpo solo.
pub struct Quadro {
    pub progetto: Progetto,
    pub blocco: Blocco,
    pub valori: Valori,
    pub riepiloghi: BTreeMap<String, Riepilogo>,
    pub stati: BTreeMap<String, (Stato, String)>,
    pub da_costruire: Vec<String>,
    pub storia: Vec<VoceChat>,
    pub nome_motore: String,
    pub tipo_agente: String,
    /// La struttura del codice prodotto, per la sezione Build.
    pub struttura: Struttura,
    /// La guida comune scritta dal coordinatore, e se vale ancora per il progetto com'è adesso.
    pub guida: Option<(String, bool)>,
    /// Le pagine sono tutte costruite, ma il gioco intero va (ri)messo insieme.
    pub insieme_da_fare: bool,
}

pub fn carica_quadro(radice: &Path, agente_forzato: Option<&str>) -> Esito<Quadro> {
    let progetto = carica_progetto(radice)?;
    let mut blocco = leggi_blocco(&progetto.radice)?;
    if !allinea_spostamenti(&progetto, &mut blocco)?.is_empty() {
        scrivi_blocco(&progetto.radice, &blocco)?;
    }
    let mut riepiloghi = BTreeMap::new();
    let mut stati = BTreeMap::new();
    for pagina in &progetto.pagine {
        if let Some(r) = leggi_riepilogo(&progetto.radice, &pagina.id)? {
            riepiloghi.insert(pagina.id.clone(), r);
        }
        stati.insert(pagina.id.clone(), stato_pagina(pagina, &blocco));
    }
    let tipo_agente = agente_forzato
        .map(str::to_string)
        .or_else(|| progetto.config.agente.as_ref().and_then(|a| a.tipo.clone()))
        .unwrap_or_else(|| "claude".to_string());
    // Se la cartella del codice non si può leggere (per esempio manca l'engine), la sezione Build resta vuota.
    let struttura = build::struttura_build(&progetto.radice)
        .unwrap_or_else(|_| Struttura { cartella: PathBuf::new(), esiste: false, file: Vec::new() });
    let impronta = impronta_progetto(&progetto);
    let guida = leggi_guida(&progetto.radice)?.map(|g| (g.testo, g.impronta == impronta));
    Ok(Quadro {
        insieme_da_fare: build::serve_insieme(&progetto, &blocco).unwrap_or(false),
        guida,
        struttura,
        da_costruire: piano(&progetto, &blocco),
        valori: leggi_valori(&progetto.radice)?,
        storia: chat::leggi_storia(&progetto.radice)?,
        nome_motore: profilo_di(&progetto.config)?.nome().to_string(),
        tipo_agente,
        riepiloghi,
        stati,
        blocco,
        progetto,
    })
}

impl Quadro {
    pub fn stato(&self, id: &str) -> Stato {
        self.stati.get(id).map(|s| s.0).unwrap_or(Stato::Scritta)
    }

    /// Il riepilogo di una pagina, solo se vale ancora per il testo attuale.
    pub fn riepilogo_attuale(&self, id: &str) -> Option<&Riepilogo> {
        let pagina = self.progetto.pagine.iter().find(|p| p.id == id)?;
        self.riepiloghi.get(id).filter(|r| r.impronta_testo == pagina.impronta_testo)
    }

    pub fn esiste(&self, id: &str) -> bool {
        self.progetto.pagine.iter().any(|p| p.id == id) || self.progetto.relazioni.iter().any(|r| r.id == id)
    }
}

#[derive(Clone, PartialEq, Eq)]
pub enum Selezione {
    Mappa,
    Valori,
    /// La struttura del codice prodotto.
    Build,
    Pagina(String),
    /// Una pagina che non esiste ancora: nasce al primo salvataggio.
    Nuova(String),
}

/// Il testo della pagina aperta, mentre viene modificato.
pub struct Editor {
    pub id: String,
    pub testo: String,
    pub originale: String,
}

impl Editor {
    pub fn modificato(&self) -> bool {
        self.testo.trim() != self.originale.trim()
    }
}

/// Modello e impegno come li mostra la finestra delle impostazioni: vuoto vuol dire «non decido qui».
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Scelta {
    pub modello: String,
    pub impegno: String,
}

/// Le impostazioni dell'agente mentre vengono modificate, prima di salvarle.
pub struct BozzaAgente {
    pub generale: Scelta,
    pub lavori: Vec<(TipoLavoro, Scelta)>,
}

fn opzione(testo: &str) -> Option<String> {
    let pulito = testo.trim();
    (!pulito.is_empty()).then(|| pulito.to_string())
}

#[derive(Clone, PartialEq, Eq)]
pub enum Lavoro {
    Build,
    Capisci(String),
    Chat { testo: String, allegati: Vec<PathBuf> },
}

/// A che punto è una pagina durante la build.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum FasePagina {
    InAttesa,
    InCorso,
    Fatta(EsitoBreve),
}

/// L'avanzamento della build in corso: quali pagine, quale passo, da quanto tempo.
pub struct Avanzamento {
    pub pagine: Vec<(String, FasePagina)>,
    /// La pagina su cui si sta lavorando, come posizione nell'elenco.
    pub indice: usize,
    pub passo: Option<Passo>,
    pub tentativo: u32,
    pub inizio: Instant,
    pub passo_da: Instant,
    /// Da quando lavora il coordinatore, finché lavora.
    pub coordinatore_da: Option<Instant>,
    /// Quando è cominciata la pagina in corso.
    pagina_da: Instant,
    /// Quanto sono durate le pagine arrivate fino in fondo: servono a stimare il tempo che manca.
    durate: Vec<Duration>,
}

impl Avanzamento {
    fn nuovo() -> Self {
        Avanzamento {
            pagine: Vec::new(),
            indice: 0,
            passo: None,
            tentativo: 0,
            inizio: Instant::now(),
            passo_da: Instant::now(),
            coordinatore_da: None,
            pagina_da: Instant::now(),
            durate: Vec::new(),
        }
    }

    /// Quanta parte della build è fatta, da 0 a 1.
    pub fn frazione(&self) -> f32 {
        if self.pagine.is_empty() {
            return 0.0;
        }
        let fatte = self.pagine.iter().filter(|(_, fase)| matches!(fase, FasePagina::Fatta(_))).count() as f32;
        let in_corso = match (self.pagine.get(self.indice), self.passo) {
            (Some((_, FasePagina::InCorso)), Some(passo)) => passo.quota(),
            _ => 0.0,
        };
        ((fatte + in_corso) / self.pagine.len() as f32).clamp(0.0, 1.0)
    }

    /// Una stima del tempo che manca, dalla durata media delle pagine già costruite in questa build.
    /// Manca finché nessuna pagina è arrivata in fondo: prima non c'è nulla su cui basarsi.
    pub fn stima_rimanente(&self) -> Option<Duration> {
        if self.durate.is_empty() {
            return None;
        }
        let media = self.durate.iter().sum::<Duration>() / self.durate.len() as u32;
        let in_attesa = self.pagine.iter().filter(|(_, fase)| *fase == FasePagina::InAttesa).count() as u32;
        let in_corso = self.pagine.iter().any(|(_, fase)| *fase == FasePagina::InCorso);
        let della_corrente = if in_corso { media.saturating_sub(self.pagina_da.elapsed()) } else { Duration::ZERO };
        Some(media * in_attesa + della_corrente)
    }

    pub fn fatte(&self) -> usize {
        self.pagine.iter().filter(|(_, fase)| matches!(fase, FasePagina::Fatta(_))).count()
    }

    fn applica(&mut self, evento: &Evento) {
        match evento {
            Evento::Riga(_) | Evento::Interrotta => {}
            Evento::Coordinamento => self.coordinatore_da = Some(Instant::now()),
            Evento::GuidaPronta => self.coordinatore_da = None,
            // Pagine riprese: si aggiungono in fondo, con un posto nuovo.
            Evento::Aggiunte { pagine } => {
                self.pagine.extend(pagine.iter().map(|p| (p.clone(), FasePagina::InAttesa)));
            }
            Evento::Piano { pagine } => {
                self.pagine = pagine.iter().map(|p| (p.clone(), FasePagina::InAttesa)).collect();
            }
            Evento::Passo { indice, passo, tentativo, .. } => {
                self.indice = *indice;
                self.passo = Some(*passo);
                self.tentativo = *tentativo;
                self.passo_da = Instant::now();
                if let Some(voce) = self.pagine.get_mut(*indice) {
                    if voce.1 == FasePagina::InAttesa {
                        self.pagina_da = Instant::now();
                    }
                    voce.1 = FasePagina::InCorso;
                }
            }
            Evento::Fatta { indice, esito, .. } => {
                if let Some(voce) = self.pagine.get_mut(*indice) {
                    voce.1 = FasePagina::Fatta(*esito);
                }
                // Contano solo le pagine arrivate a scrivere il codice: le altre si fermano subito.
                if matches!(esito, EsitoBreve::Costruita | EsitoBreve::Fallita) {
                    self.durate.push(self.pagina_da.elapsed());
                }
                self.passo = None;
            }
        }
    }
}

enum Messaggio {
    Riga(String),
    Evento(Evento),
    Build(Result<Resoconto, String>),
    Capito(Result<(), String>),
    Archiviato(Result<VoceChat, String>),
}

pub struct Sessione {
    pub radice: PathBuf,
    pub quadro: Quadro,
    pub selezione: Selezione,
    pub editor: Option<Editor>,
    /// I rami dell'albero chiusi.
    pub chiusi: BTreeSet<String>,
    /// L'indirizzo che si sta scrivendo per una pagina nuova.
    pub nuova_pagina: Option<String>,
    pub testo_chat: String,
    /// I file che partiranno con il prossimo messaggio della chat.
    pub allegati_chat: Vec<PathBuf>,
    /// L'avanzamento della build, finché è in corso.
    pub avanzamento: Option<Avanzamento>,
    /// Serve a fermare la build in corso.
    pub interruttore: Option<Interruttore>,
    /// Se impostato, la prossima build costruisce solo questa pagina.
    pub build_solo: Option<String>,
    /// Il file del codice prodotto aperto nella sezione Build: percorso e contenuto.
    pub file_build: Option<(String, String)>,
    pub conferma_da_solo: bool,
    pub build_aperta: bool,
    pub righe_build: Vec<String>,
    pub resoconto: Option<Resoconto>,
    pub errore_build: Option<String>,
    pub in_corso: Option<Lavoro>,
    /// La pagina di cui si sta chiedendo conferma prima di eliminarla.
    pub da_eliminare: Option<String>,
    /// La finestra delle impostazioni dell'agente, se è aperta.
    pub impostazioni: Option<BozzaAgente>,
    /// Le risposte che si stanno scrivendo alle domande dell'agente, una per casella.
    pub risposte: BTreeMap<String, String>,
    agente_forzato: Option<String>,
    tx: Sender<Messaggio>,
    rx: Receiver<Messaggio>,
}

impl Sessione {
    pub fn apri(radice: &Path, agente_forzato: Option<String>) -> Esito<Self> {
        let quadro = carica_quadro(radice, agente_forzato.as_deref())?;
        let (tx, rx) = channel();
        Ok(Sessione {
            radice: quadro.progetto.radice.clone(),
            quadro,
            selezione: Selezione::Mappa,
            editor: None,
            chiusi: BTreeSet::new(),
            nuova_pagina: None,
            testo_chat: String::new(),
            allegati_chat: Vec::new(),
            avanzamento: None,
            interruttore: None,
            build_solo: None,
            file_build: None,
            conferma_da_solo: false,
            build_aperta: false,
            righe_build: Vec::new(),
            resoconto: None,
            errore_build: None,
            in_corso: None,
            da_eliminare: None,
            impostazioni: None,
            risposte: BTreeMap::new(),
            agente_forzato,
            tx,
            rx,
        })
    }

    /// Rilegge il progetto dal disco. Se la pagina aperta non esiste più, si torna alla mappa.
    pub fn ricarica(&mut self) -> Esito<()> {
        self.quadro = carica_quadro(&self.radice, self.agente_forzato.as_deref())?;
        if let Some((percorso, _)) = self.file_build.clone() {
            self.file_build = build::leggi_file_build(&self.radice, &percorso).ok().map(|testo| (percorso, testo));
        }
        if let Selezione::Pagina(id) = &self.selezione {
            if !self.quadro.esiste(id) {
                self.selezione = Selezione::Mappa;
                self.editor = None;
            }
        }
        Ok(())
    }

    /// Ricarica dal disco anche il testo della pagina aperta, se non ci sono modifiche in sospeso.
    pub fn ricarica_tutto(&mut self) -> Esito<()> {
        self.ricarica()?;
        let pulito = self.editor.as_ref().map(|e| !e.modificato()).unwrap_or(false);
        if pulito {
            if let Selezione::Pagina(id) = self.selezione.clone() {
                self.apri_editor(&id)?;
            }
        }
        Ok(())
    }

    fn apri_editor(&mut self, id: &str) -> Esito<()> {
        let testo = chat::leggi_testo_pagina(&self.radice, id)?.unwrap_or_default().trim_end().to_string();
        self.editor = Some(Editor { id: id.to_string(), originale: testo.clone(), testo });
        Ok(())
    }

    pub fn scegli(&mut self, selezione: Selezione) -> Esito<()> {
        match &selezione {
            Selezione::Pagina(id) => self.apri_editor(id)?,
            Selezione::Nuova(id) => {
                self.editor = Some(Editor { id: id.clone(), testo: String::new(), originale: String::new() })
            }
            _ => self.editor = None,
        }
        self.selezione = selezione;
        Ok(())
    }

    pub fn salva_pagina(&mut self) -> Esito<()> {
        let Some(editor) = &self.editor else { return Ok(()) };
        let id = chat::indirizzo_pulito(&editor.id)?;
        if matches!(self.selezione, Selezione::Nuova(_)) && chat::leggi_testo_pagina(&self.radice, &id)?.is_some() {
            return Err(Errore(if crate::lingua::inglese() {
                format!("The page \"{id}\" already exists.")
            } else {
                format!("La pagina \"{id}\" esiste già.")
            }));
        }
        chat::scrivi_testo_pagina(&self.radice, &id, &editor.testo)?;
        self.ricarica()?;
        self.scegli(Selezione::Pagina(id))
    }

    pub fn elimina_pagina(&mut self, id: &str) -> Esito<()> {
        chat::cancella_pagina(&self.radice, id)?;
        self.selezione = Selezione::Mappa;
        self.editor = None;
        self.ricarica()
    }

    pub fn conferma(&mut self, id: &str) -> Esito<()> {
        build::conferma(&self.radice, id)?;
        self.ricarica()
    }

    pub fn segna_provata(&mut self, id: &str) -> Esito<()> {
        build::segna_provata(&self.radice, id)?;
        self.ricarica()
    }

    pub fn imposta_valore(&mut self, pagina: &str, chiave: &str, valore: f64) -> Esito<()> {
        build::imposta_valore(&self.radice, pagina, chiave, valore)?;
        self.ricarica()
    }

    /// Apre la finestra delle impostazioni con le scelte scritte nel progetto.
    pub fn apri_impostazioni(&mut self) -> Esito<()> {
        let agente = leggi_config(&self.radice)?.agente.unwrap_or_default();
        let testo = |v: &Option<String>| v.clone().unwrap_or_default();
        self.impostazioni = Some(BozzaAgente {
            generale: Scelta { modello: testo(&agente.modello), impegno: testo(&agente.impegno) },
            lavori: TipoLavoro::TUTTI
                .iter()
                .map(|lavoro| {
                    let sua = agente.lavori.get(lavoro.chiave());
                    let scelta = Scelta {
                        modello: sua.map(|s| testo(&s.modello)).unwrap_or_default(),
                        impegno: sua.map(|s| testo(&s.impegno)).unwrap_or_default(),
                    };
                    (*lavoro, scelta)
                })
                .collect(),
        });
        Ok(())
    }

    /// Scrive le scelte in `progetto.json`. Valgono dal prossimo lavoro.
    pub fn salva_impostazioni(&mut self) -> Esito<()> {
        let Some(bozza) = self.impostazioni.take() else { return Ok(()) };
        let mut config = leggi_config(&self.radice)?;
        let agente = config.agente.get_or_insert_with(ConfigAgente::default);
        agente.modello = opzione(&bozza.generale.modello);
        agente.impegno = opzione(&bozza.generale.impegno);
        for (lavoro, scelta) in &bozza.lavori {
            let sua = SceltaLavoro { modello: opzione(&scelta.modello), impegno: opzione(&scelta.impegno) };
            if sua.modello.is_none() && sua.impegno.is_none() {
                agente.lavori.remove(lavoro.chiave());
            } else {
                agente.lavori.insert(lavoro.chiave().to_string(), sua);
            }
        }
        scrivi_config(&self.radice, &config)?;
        self.ricarica()
    }

    /// Scrive nella pagina le risposte date alle domande del riepilogo.
    /// Restituisce `true` se ne ha scritta almeno una: allora il riepilogo va rifatto.
    pub fn rispondi_pagina(&mut self, id: &str) -> Esito<bool> {
        let domande = self.quadro.riepilogo_attuale(id).map(|r| r.domande.clone()).unwrap_or_default();
        let coppie: Vec<(String, String)> = domande
            .iter()
            .enumerate()
            .map(|(i, domanda)| (domanda.clone(), self.risposte.get(&chiave_risposta_pagina(id, i)).cloned().unwrap_or_default()))
            .collect();
        let scritte = chat::rispondi_alle_domande(&self.radice, id, &coppie)?;
        for i in 0..domande.len() {
            self.risposte.remove(&chiave_risposta_pagina(id, i));
        }
        self.ricarica_tutto()?;
        Ok(scritte > 0)
    }

    pub fn annulla_chat(&mut self, id: &str) -> Esito<()> {
        chat::annulla(&self.radice, id)?;
        self.ricarica_tutto()
    }

    /// Avvia un lavoro lungo in un filo separato. Uno alla volta.
    pub fn avvia(&mut self, lavoro: Lavoro, ctx: &egui::Context) {
        if self.in_corso.is_some() {
            return;
        }
        if lavoro == Lavoro::Build {
            self.righe_build.clear();
            self.resoconto = None;
            self.errore_build = None;
            self.build_aperta = true;
            self.avanzamento = Some(Avanzamento::nuovo());
            self.interruttore = Some(Interruttore::nuovo());
        }
        self.in_corso = Some(lavoro.clone());

        let radice = self.radice.clone();
        let forzato = self.agente_forzato.clone();
        let auto = self.conferma_da_solo;
        let interruttore = self.interruttore.clone();
        let solo = self.build_solo.clone();
        // La pagina aperta in questo momento: dà un argomento alla chat.
        let aperta = match &self.selezione {
            Selezione::Pagina(id) => Some(id.clone()),
            _ => None,
        };
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let manda = |m: Messaggio| {
                let _ = tx.send(m);
                ctx.request_repaint();
            };
            let agente = leggi_config(&radice).and_then(|config| crea_agente(&config, forzato.as_deref(), None));
            let mut agente = match agente {
                Ok(a) => a,
                Err(e) => {
                    manda(match lavoro {
                        Lavoro::Build => Messaggio::Build(Err(e.0)),
                        Lavoro::Capisci(_) => Messaggio::Capito(Err(e.0)),
                        Lavoro::Chat { .. } => Messaggio::Archiviato(Err(e.0)),
                    });
                    return;
                }
            };
            match lavoro {
                Lavoro::Build => {
                    manda(Messaggio::Riga(if crate::lingua::inglese() {
                        format!("Build with the {} agent", agente.nome())
                    } else {
                        format!("Build con l'agente {}", agente.nome())
                    }));
                    let esito = build::build_interrompibile(
                        &radice,
                        agente.as_mut(),
                        auto,
                        &mut |evento| manda(Messaggio::Evento(evento)),
                        interruttore.as_ref(),
                        solo.as_deref(),
                    );
                    manda(Messaggio::Build(esito.map_err(|e| e.0)));
                }
                Lavoro::Capisci(id) => {
                    let esito = build::capisci(&radice, &id, agente.as_mut()).map(|_| ()).map_err(|e| e.0);
                    manda(Messaggio::Capito(esito));
                }
                Lavoro::Chat { testo, allegati } => {
                    let esito = chat::archivia(&radice, &testo, agente.as_mut(), aperta.as_deref(), &allegati).map_err(|e| e.0);
                    manda(Messaggio::Archiviato(esito));
                }
            }
        });
    }

    /// Dice se una pagina è un documento (si legge, non diventa codice) oppure no.
    pub fn imposta_documento(&mut self, id: &str, documento: bool) -> Esito<()> {
        progetto::imposta_documento(&self.radice, id, documento)?;
        self.ricarica()
    }

    /// La pagina su cui la build sta lavorando in questo momento.
    pub fn pagina_in_costruzione(&self) -> Option<&str> {
        let avanzamento = self.avanzamento.as_ref()?;
        avanzamento.pagine.get(avanzamento.indice).filter(|(_, fase)| *fase == FasePagina::InCorso).map(|(id, _)| id.as_str())
    }

    /// Chiede alla build in corso di fermarsi. Il lavoro a metà viene tolto, quello finito resta.
    pub fn interrompi_build(&mut self) {
        if let Some(interruttore) = &self.interruttore {
            interruttore.interrompi();
        }
    }

    /// `true` da quando è stato chiesto di fermare la build a quando si è fermata davvero.
    pub fn interruzione_richiesta(&self) -> bool {
        self.interruttore.as_ref().map(|i| i.richiesto()).unwrap_or(false)
    }

    /// Apre un file del codice prodotto nella sezione Build.
    pub fn apri_file_build(&mut self, percorso: &str) -> Esito<()> {
        let testo = build::leggi_file_build(&self.radice, percorso)?;
        self.file_build = Some((percorso.to_string(), testo));
        Ok(())
    }

    /// L'argomento della chat: la pagina aperta, oppure nessuno per la chat generale.
    pub fn argomento_chat(&self) -> Option<String> {
        match &self.selezione {
            Selezione::Pagina(id) => Some(id.clone()),
            _ => None,
        }
    }

    /// Raccoglie ciò che i lavori in corso hanno prodotto. Restituisce gli errori da mostrare.
    pub fn ricevi(&mut self) -> Vec<String> {
        let mut errori = Vec::new();
        while let Ok(messaggio) = self.rx.try_recv() {
            match messaggio {
                Messaggio::Riga(riga) => self.righe_build.push(riga),
                Messaggio::Evento(evento) => {
                    // La riga è scritta nella lingua dell'interfaccia.
                    if let Some(riga) = crate::lingua::riga_evento(&evento) {
                        self.righe_build.push(riga);
                    }
                    if let Some(avanzamento) = self.avanzamento.as_mut() {
                        avanzamento.applica(&evento);
                    }
                    // A ogni pagina finita si rilegge il progetto: così stati, riepiloghi e domande
                    // si vedono subito, senza aspettare la fine della build.
                    if evento == Evento::GuidaPronta {
                        if let Err(e) = self.ricarica() {
                            errori.push(e.0);
                        }
                    }
                    if let Evento::Fatta { esito, .. } = &evento {
                        if matches!(esito, EsitoBreve::Domande | EsitoBreve::DaConfermare) {
                            self.build_aperta = true;
                        }
                        if let Err(e) = self.ricarica() {
                            errori.push(e.0);
                        }
                    }
                }
                Messaggio::Build(esito) => {
                    self.in_corso = None;
                    self.avanzamento = None;
                    self.interruttore = None;
                    match esito {
                        Ok(resoconto) => self.resoconto = Some(resoconto),
                        Err(e) => self.errore_build = Some(e),
                    }
                    if let Err(e) = self.ricarica_tutto() {
                        errori.push(e.0);
                    }
                }
                Messaggio::Capito(esito) => {
                    self.in_corso = None;
                    if let Err(e) = esito {
                        errori.push(e);
                    }
                    if let Err(e) = self.ricarica() {
                        errori.push(e.0);
                    }
                }
                Messaggio::Archiviato(esito) => {
                    let (inviato, allegati) = match self.in_corso.take() {
                        Some(Lavoro::Chat { testo, allegati }) => (testo, allegati),
                        _ => (String::new(), Vec::new()),
                    };
                    match esito {
                        Ok(voce) => {
                            let unica = (voce.modifiche.len() == 1).then(|| voce.modifiche[0].pagina.clone());
                            if let Err(e) = self.ricarica_tutto() {
                                errori.push(e.0);
                            }
                            // Se il messaggio ha toccato una sola pagina, la si apre.
                            let libero = self.editor.as_ref().map(|e| !e.modificato()).unwrap_or(true);
                            if let (Some(id), true) = (unica, libero) {
                                if let Err(e) = self.scegli(Selezione::Pagina(id)) {
                                    errori.push(e.0);
                                }
                            }
                        }
                        Err(e) => {
                            // Il messaggio non va perso: torna nella casella, con i suoi allegati.
                            self.testo_chat = inviato;
                            self.allegati_chat = allegati;
                            errori.push(e);
                        }
                    }
                }
            }
        }
        errori
    }
}
