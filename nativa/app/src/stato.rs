//! Lo stato dell'app: il progetto aperto, cosa è selezionato, e i lavori lunghi
//! (build, riepilogo, chat) che girano in un filo separato per non bloccare la finestra.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui;
use pagine_motore::agenti::{crea_agente, Interruttore, TipoLavoro};
use pagine_motore::asset::{self, CatalogoAsset, RichiestaKimodo, StatoKimodo, VoceAsset};
use pagine_motore::blocco::{allinea_spostamenti, leggi_blocco, leggi_riepilogo, piano, scrivi_blocco, stato_pagina, Blocco, Riepilogo, Stato};
use pagine_motore::build::{self, EsitoBreve, Evento, Passo, Resoconto, Struttura};
use pagine_motore::chat::{self, VoceChat};
use pagine_motore::flusso::{self, EsitoAnalisi, EsitoBuildDiff, EsitoInit};
use pagine_motore::guida::{impronta_progetto, leggi_guida};
use pagine_motore::profili::profilo_di;
use pagine_motore::progetto::{
    self, carica_progetto, leggi_config, leggi_valori, scrivi_config, ConfigAgente, Progetto, SceltaLavoro, Valori,
};
use pagine_motore::roadmap::{self, Roadmap, StatoTraguardo};
use pagine_motore::snapshot::{self, DiffProgetto};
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
    /// La roadmap viva generata dal GDD, se presente.
    pub roadmap: Option<Roadmap>,
    /// Il contenuto del GDD (`documenti/gdd`), se presente.
    pub gdd: Option<String>,
    /// Diff esatto tra le pagine attuali e l'ultimo snapshot sincronizzato col codice.
    pub diff: DiffProgetto,
    /// Catalogo dei modelli 3D e delle animazioni Kimodo del progetto.
    pub catalogo_asset: CatalogoAsset,
    /// Stato del rilevamento locale di NVIDIA Kimodo (AMD).
    pub stato_kimodo: StatoKimodo,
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
    let roadmap = roadmap::leggi_roadmap(&progetto.radice)?;
    let gdd = roadmap::leggi_gdd(&progetto.radice)?;
    let diff = snapshot::calcola_diff(&progetto.radice)?;
    let catalogo_asset = asset::leggi_catalogo(&progetto.radice)?;
    let stato_kimodo = asset::rileva_kimodo(&progetto.config);
    Ok(Quadro {
        insieme_da_fare: build::serve_insieme(&progetto, &blocco).unwrap_or(false),
        guida,
        roadmap,
        gdd,
        diff,
        catalogo_asset,
        stato_kimodo,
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
    Roadmap,
    Mappa,
    Valori,
    /// Modelli 3D e animazioni generate con NVIDIA Kimodo (AMD).
    Asset,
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
    pub tipo: String,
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
    BuildDiff,
    AnalizzaCodice,
    InitGdd(String),
    RigeneraRoadmap,
    Capisci(String),
    Chat { testo: String, allegati: Vec<PathBuf> },
}

/// Modulo di importazione per un nuovo modello 3D nella vista Asset.
#[derive(Default)]
pub struct BozzaModello3d {
    pub file_origine: Option<PathBuf>,
    pub nome: String,
    pub pagina: String,
    pub note: String,
}

/// Modulo di generazione animazioni 3D con NVIDIA Kimodo (AMD).
pub struct BozzaKimodo {
    pub nome: String,
    pub prompt: String,
    pub durata_secondi: f64,
    pub passi: u32,
    pub seme: i64,
    pub backend: String,
    pub esporta_fbx: bool,
    pub modello_asset: String,
    pub pagina: String,
    pub note: String,
}

impl Default for BozzaKimodo {
    fn default() -> Self {
        BozzaKimodo {
            nome: String::new(),
            prompt: String::new(),
            durata_secondi: 4.0,
            passi: 50,
            seme: 42,
            backend: "vulkan".to_string(),
            esporta_fbx: false,
            modello_asset: String::new(),
            pagina: String::new(),
            note: String::new(),
        }
    }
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
    /// Il coordinatore sta ripulendo il codice dopo un ritocco, non scrivendo la guida.
    pub pulizia: bool,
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
            pulizia: false,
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
            Evento::Pulizia => {
                self.coordinatore_da = Some(Instant::now());
                self.pulizia = true;
            }
            Evento::Coordinamento => self.coordinatore_da = Some(Instant::now()),
            Evento::GuidaPronta => self.coordinatore_da = None,
            // Pagine riprese: si aggiungono in fondo, con un posto nuovo.
            Evento::Aggiunte { pagine } => {
                self.pagine.extend(pagine.iter().map(|p| (p.clone(), FasePagina::InAttesa)));
            }
            Evento::Piano { pagine } => {
                // Il piano arriva a pulizia finita.
                if self.pulizia {
                    self.pulizia = false;
                    self.coordinatore_da = None;
                }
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
    StatoLavoro(String),
    Evento(Evento),
    Build(Result<Resoconto, String>),
    BuildDiff(Result<EsitoBuildDiff, String>),
    AnalisiCodice(Result<EsitoAnalisi, String>),
    KimodoLog(String),
    Kimodo(Result<VoceAsset, String>),
    InitGdd(Result<EsitoInit, String>),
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
    /// Traguardo della Roadmap agganciato alla Chat: `(id, titolo)`.
    pub traguardo_attivo: Option<(String, String)>,
    /// Bozza del GDD nella schermata Init.
    pub bozza_gdd: String,
    /// Esito dell'ultima Build chirurgica da Diff manuale.
    pub esito_diff: Option<EsitoBuildDiff>,
    /// Breve frase di stato mentre lavora l'agente (chat, build diff, init).
    pub stato_lavoro: String,
    /// Righe di avanzamento live emesse dall'agente durante il lavoro corrente.
    pub log_lavoro: Vec<String>,
    /// Istante di avvio del lavoro corrente, per mostrare il tempo trascorso.
    pub inizio_lavoro: Option<Instant>,
    /// Eventuale errore dell'ultimo messaggio in chat (resta visibile finché non viene chiuso).
    pub errore_chat: Option<String>,
    /// Bozza del modulo di importazione modelli 3D.
    pub bozza_modello: BozzaModello3d,
    /// Asset 3D e animazioni selezionati con checkbox per l'integrazione multipla in chat.
    pub asset_selezionati: BTreeSet<String>,
    /// Preview 3D interattiva dell'animazione BVH aperta nella vista Asset 3D.
    pub anteprima: Option<crate::anteprima::AnteprimaAnimazione>,
    /// Bozza del generatore di animazioni NVIDIA Kimodo (AMD).
    pub bozza_kimodo: BozzaKimodo,
    /// Testo multi-riga per accodare più animazioni Kimodo insieme (`nome | durata | prompt`).
    pub bozza_batch_kimodo: String,
    /// Coda indipendente di animazioni Kimodo (gira in parallelo alla Chat/Build, una alla volta su GPU AMD per evitare OOM).
    pub coda_kimodo: VecDeque<RichiestaKimodo>,
    /// Animazione Kimodo attualmente in generazione.
    pub kimodo_attivo: Option<RichiestaKimodo>,
    pub kimodo_interruttore: Option<Interruttore>,
    pub kimodo_inizio: Option<Instant>,
    pub kimodo_stato: String,
    pub kimodo_log: Vec<String>,
    pub kimodo_fatti: usize,
    pub kimodo_totali: usize,
    agente_forzato: Option<String>,
    tx: Sender<Messaggio>,
    rx: Receiver<Messaggio>,
}

impl Sessione {
    pub fn apri(radice: &Path, agente_forzato: Option<String>) -> Esito<Self> {
        let quadro = carica_quadro(radice, agente_forzato.as_deref())?;
        let bozza_gdd = quadro.gdd.clone().unwrap_or_default();
        let mut bozza_kimodo = BozzaKimodo::default();
        if let Some(k) = &quadro.progetto.config.kimodo {
            if let Some(b) = &k.backend {
                bozza_kimodo.backend = b.clone();
            }
            if let Some(p) = k.passi {
                bozza_kimodo.passi = p;
            }
            bozza_kimodo.esporta_fbx = k.esporta_fbx;
        }
        let (tx, rx) = channel();
        Ok(Sessione {
            radice: quadro.progetto.radice.clone(),
            quadro,
            selezione: Selezione::Roadmap,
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
            traguardo_attivo: None,
            bozza_gdd,
            esito_diff: None,
            stato_lavoro: String::new(),
            log_lavoro: Vec::new(),
            inizio_lavoro: None,
            errore_chat: None,
            bozza_modello: BozzaModello3d::default(),
            asset_selezionati: BTreeSet::new(),
            anteprima: None,
            bozza_kimodo,
            bozza_batch_kimodo: String::new(),
            coda_kimodo: VecDeque::new(),
            kimodo_attivo: None,
            kimodo_interruttore: None,
            kimodo_inizio: None,
            kimodo_stato: String::new(),
            kimodo_log: Vec::new(),
            kimodo_fatti: 0,
            kimodo_totali: 0,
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
        let _ = flusso::notifica_modifica_manuale(&self.radice, &id);
        self.ricarica()?;
        self.scegli(Selezione::Pagina(id))
    }

    pub fn elimina_pagina(&mut self, id: &str) -> Esito<()> {
        chat::cancella_pagina(&self.radice, id)?;
        let _ = flusso::notifica_modifica_manuale(&self.radice, id);
        self.selezione = Selezione::Roadmap;
        self.editor = None;
        self.ricarica()
    }

    pub fn imposta_stato_traguardo(&mut self, id: &str, stato: StatoTraguardo) -> Esito<()> {
        roadmap::imposta_stato_traguardo(&self.radice, id, stato)?;
        self.ricarica()
    }

    pub fn allinea_snapshot(&mut self) -> Esito<()> {
        snapshot::salva_snapshot(&self.radice)?;
        self.ricarica()
    }

    pub fn apri_anteprima(&mut self, id: &str) -> Esito<()> {
        let Some(voce) = self.quadro.catalogo_asset.voce(id).cloned() else {
            return Err(Errore(format!("Animazione \"{id}\" non trovata nel catalogo.")));
        };
        let profilo = profilo_di(&self.quadro.progetto.config)?;
        let dir_build = build::dir_build_di(&self.radice, profilo.as_ref(), &self.quadro.progetto.config)?;
        let Some(file_bvh) = pagine_motore::bvh::trova_bvh_per_asset(&dir_build, &voce) else {
            return Err(Errore(format!(
                "Non trovo il file .bvh di \"{id}\" per la preview 3D (rigenera l'animazione con Kimodo)."
            )));
        };
        let anim = pagine_motore::bvh::carica_bvh(&file_bvh)?;
        self.anteprima = Some(crate::anteprima::AnteprimaAnimazione::nuova(voce.id, anim));
        Ok(())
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
        let tipo = match agente.tipo.as_deref().map(str::trim) {
            Some("agy" | "antigravity" | "gemini") => "agy".to_string(),
            Some(altro) if !altro.is_empty() => altro.to_string(),
            _ => "claude".to_string(),
        };
        self.impostazioni = Some(BozzaAgente {
            tipo,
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
        agente.tipo = opzione(&bozza.tipo);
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
        self.log_lavoro.clear();
        self.inizio_lavoro = Some(Instant::now());
        if matches!(lavoro, Lavoro::Chat { .. }) {
            self.errore_chat = None;
        }
        if lavoro == Lavoro::Build {
            self.righe_build.clear();
            self.resoconto = None;
            self.errore_build = None;
            self.build_aperta = true;
            self.avanzamento = Some(Avanzamento::nuovo());
            self.interruttore = Some(Interruttore::nuovo());
        } else if matches!(
            lavoro,
            Lavoro::BuildDiff | Lavoro::AnalizzaCodice | Lavoro::InitGdd(_) | Lavoro::RigeneraRoadmap
        ) {
            self.righe_build.clear();
            self.esito_diff = None;
            self.errore_build = None;
            self.interruttore = Some(Interruttore::nuovo());
            self.stato_lavoro = match &lavoro {
                Lavoro::BuildDiff => "Applico le modifiche delle pagine al codice…".to_string(),
                Lavoro::AnalizzaCodice => "Analizzo il codice esistente ed estraggo le pagine…".to_string(),
                Lavoro::InitGdd(_) | Lavoro::RigeneraRoadmap => "Genero la roadmap dal GDD…".to_string(),
                _ => String::new(),
            };
        } else if matches!(lavoro, Lavoro::Chat { .. }) {
            self.interruttore = Some(Interruttore::nuovo());
            self.stato_lavoro = "L'agente sta lavorando…".to_string();
        }
        self.in_corso = Some(lavoro.clone());

        let radice = self.radice.clone();
        let forzato = self.agente_forzato.clone();
        let auto = self.conferma_da_solo;
        let interruttore = self.interruttore.clone();
        let solo = self.build_solo.clone();
        let traguardo_id = self.traguardo_attivo.as_ref().map(|(id, _)| id.clone());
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
                Ok(mut a) => {
                    if let Some(i) = &interruttore {
                        a.imposta_interruttore(i.clone());
                    }
                    let tx_oss = tx.clone();
                    let ctx_oss = ctx.clone();
                    a.imposta_osservatore(Arc::new(move |riga: &str| {
                        let _ = tx_oss.send(Messaggio::StatoLavoro(riga.to_string()));
                        ctx_oss.request_repaint();
                    }));
                    a
                }
                Err(e) => {
                    manda(match lavoro {
                        Lavoro::Build => Messaggio::Build(Err(e.0)),
                        Lavoro::BuildDiff => Messaggio::BuildDiff(Err(e.0)),
                        Lavoro::AnalizzaCodice => Messaggio::AnalisiCodice(Err(e.0)),
                        Lavoro::InitGdd(_) | Lavoro::RigeneraRoadmap => Messaggio::InitGdd(Err(e.0)),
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
                Lavoro::BuildDiff => {
                    let esito = flusso::applica_diff_pagine(&radice, agente.as_mut(), &mut |riga| {
                        manda(Messaggio::StatoLavoro(riga.to_string()));
                        manda(Messaggio::Riga(riga.to_string()));
                    })
                    .map_err(|e| e.0);
                    manda(Messaggio::BuildDiff(esito));
                }
                Lavoro::AnalizzaCodice => {
                    let esito = flusso::estrai_da_codice(&radice, agente.as_mut(), &mut |riga| {
                        manda(Messaggio::StatoLavoro(riga.to_string()));
                        manda(Messaggio::Riga(riga.to_string()));
                    })
                    .map_err(|e| e.0);
                    manda(Messaggio::AnalisiCodice(esito));
                }
                Lavoro::InitGdd(testo) => {
                    let esito = flusso::init_da_gdd(&radice, &testo, agente.as_mut()).map_err(|e| e.0);
                    manda(Messaggio::InitGdd(esito));
                }
                Lavoro::RigeneraRoadmap => {
                    let esito = flusso::rigenera_roadmap(&radice, agente.as_mut()).map_err(|e| e.0);
                    manda(Messaggio::InitGdd(esito));
                }
                Lavoro::Capisci(id) => {
                    let esito = build::capisci(&radice, &id, agente.as_mut()).map(|_| ()).map_err(|e| e.0);
                    manda(Messaggio::Capito(esito));
                }
                Lavoro::Chat { testo, allegati } => {
                    let esito = flusso::chat_sviluppa(
                        &radice,
                        &testo,
                        aperta.as_deref(),
                        traguardo_id.as_deref(),
                        &allegati,
                        agente.as_mut(),
                        &mut |riga| {
                            manda(Messaggio::StatoLavoro(riga.to_string()));
                        },
                    )
                    .map_err(|e| e.0);
                    manda(Messaggio::Archiviato(esito));
                }
            }
        });
    }

    /// Aggiunge un'animazione alla coda Kimodo (indipendente da Chat/Build) e avvia subito se la GPU è libera.
    pub fn accoda_kimodo(&mut self, req: RichiestaKimodo, ctx: &egui::Context) {
        if self.kimodo_attivo.is_none() && self.coda_kimodo.is_empty() {
            self.kimodo_fatti = 0;
            self.kimodo_totali = 0;
        }
        self.coda_kimodo.push_back(req);
        self.kimodo_totali += 1;
        self.avanza_coda_kimodo(ctx);
    }

    /// Analizza righe nel formato `nome | durata | prompt` (o `nome | prompt`) e le accoda tutte su Kimodo.
    pub fn accoda_batch_kimodo(&mut self, testo: &str, ctx: &egui::Context) -> Esito<usize> {
        let mut aggiunte = 0usize;
        let b = &self.bozza_kimodo;
        let backend = b.backend.clone();
        let passi = b.passi;
        let seme_base = b.seme;
        let esporta_fbx = b.esporta_fbx;
        let modello_asset = (!b.modello_asset.trim().is_empty()).then(|| b.modello_asset.clone());
        let pagina = (!b.pagina.trim().is_empty()).then(|| b.pagina.clone());
        let durata_default = b.durata_secondi;

        for (i, riga) in testo.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).enumerate() {
            let parti: Vec<&str> = riga.split('|').map(str::trim).collect();
            let (nome, durata, prompt) = match parti.as_slice() {
                [n, d, p, ..] if !n.is_empty() && !p.is_empty() => {
                    let dur = d.trim_end_matches('s').trim().replace(',', ".").parse::<f64>().unwrap_or(durata_default);
                    (*n, dur, *p)
                }
                [n, p] if !n.is_empty() && !p.is_empty() => (*n, durata_default, *p),
                _ => continue,
            };
            self.accoda_kimodo(
                RichiestaKimodo {
                    nome: nome.to_string(),
                    prompt: prompt.to_string(),
                    durata_secondi: durata.clamp(0.5, 20.0),
                    passi,
                    seme: seme_base + i as i64,
                    backend: backend.clone(),
                    esporta_fbx,
                    modello_asset: modello_asset.clone(),
                    pagina: pagina.clone(),
                    note: String::new(),
                },
                ctx,
            );
            aggiunte += 1;
        }
        if aggiunte == 0 {
            return Err(Errore::nuovo("Scrivi almeno una riga nel formato: nome | durata | prompt"));
        }
        Ok(aggiunte)
    }

    /// Se la GPU è libera e ci sono animazioni in coda, avvia la prossima su un thread dedicato.
    pub fn avanza_coda_kimodo(&mut self, ctx: &egui::Context) {
        if self.kimodo_attivo.is_some() {
            return;
        }
        let Some(req) = self.coda_kimodo.pop_front() else {
            return;
        };
        let interr = Interruttore::nuovo();
        self.kimodo_stato = format!("Kimodo AMD sta generando «{}»…", req.nome);
        self.kimodo_log.clear();
        self.kimodo_inizio = Some(Instant::now());
        self.kimodo_interruttore = Some(interr.clone());
        self.kimodo_attivo = Some(req.clone());

        let radice = self.radice.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let manda = |m: Messaggio| {
                let _ = tx.send(m);
                ctx.request_repaint();
            };
            let esito = asset::genera_animazione_kimodo(&radice, &req, Some(&interr), &mut |riga| {
                manda(Messaggio::KimodoLog(riga.to_string()));
            })
            .map_err(|e| e.0);
            manda(Messaggio::Kimodo(esito));
        });
    }

    /// Ferma la generazione Kimodo in corso e svuota la coda in attesa.
    pub fn interrompi_kimodo(&mut self) {
        self.coda_kimodo.clear();
        if let Some(i) = &self.kimodo_interruttore {
            i.interrompi();
        }
    }

    pub fn kimodo_interruzione_richiesta(&self) -> bool {
        self.kimodo_interruttore.as_ref().map(|i| i.richiesto()).unwrap_or(false)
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
                Messaggio::StatoLavoro(testo) => {
                    let pulito = testo.trim().to_string();
                    if !pulito.is_empty() {
                        if self.log_lavoro.last().map(String::as_str) != Some(pulito.as_str()) {
                            self.log_lavoro.push(pulito.clone());
                            if self.log_lavoro.len() > 40 {
                                let eccesso = self.log_lavoro.len() - 40;
                                self.log_lavoro.drain(..eccesso);
                            }
                        }
                        self.stato_lavoro = pulito;
                    }
                }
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
                    self.inizio_lavoro = None;
                    self.stato_lavoro.clear();
                    match esito {
                        Ok(resoconto) => self.resoconto = Some(resoconto),
                        Err(e) => self.errore_build = Some(e),
                    }
                    if let Err(e) = self.ricarica_tutto() {
                        errori.push(e.0);
                    }
                }
                Messaggio::BuildDiff(esito) => {
                    self.in_corso = None;
                    self.interruttore = None;
                    self.inizio_lavoro = None;
                    self.stato_lavoro.clear();
                    self.build_aperta = true;
                    match esito {
                        Ok(res) => self.esito_diff = Some(res),
                        Err(e) => self.errore_build = Some(e),
                    }
                    if let Err(e) = self.ricarica_tutto() {
                        errori.push(e.0);
                    }
                }
                Messaggio::AnalisiCodice(esito) => {
                    self.in_corso = None;
                    self.interruttore = None;
                    self.inizio_lavoro = None;
                    self.stato_lavoro.clear();
                    match esito {
                        Ok(_) => {
                            self.selezione = Selezione::Roadmap;
                        }
                        Err(e) => errori.push(e),
                    }
                    if let Err(e) = self.ricarica_tutto() {
                        errori.push(e.0);
                    }
                }
                Messaggio::KimodoLog(testo) => {
                    let pulito = testo.trim().to_string();
                    if !pulito.is_empty() {
                        if self.kimodo_log.last().map(String::as_str) != Some(pulito.as_str()) {
                            self.kimodo_log.push(pulito.clone());
                            if self.kimodo_log.len() > 30 {
                                let eccesso = self.kimodo_log.len() - 30;
                                self.kimodo_log.drain(..eccesso);
                            }
                        }
                        self.kimodo_stato = pulito;
                    }
                }
                Messaggio::Kimodo(esito) => {
                    self.kimodo_attivo = None;
                    self.kimodo_interruttore = None;
                    self.kimodo_inizio = None;
                    self.kimodo_stato.clear();
                    self.kimodo_fatti += 1;
                    if let Err(e) = esito {
                        errori.push(e);
                    }
                    if self.coda_kimodo.is_empty() {
                        self.kimodo_fatti = 0;
                        self.kimodo_totali = 0;
                    }
                    if let Err(e) = self.ricarica_tutto() {
                        errori.push(e.0);
                    }
                }
                Messaggio::InitGdd(esito) => {
                    self.in_corso = None;
                    self.interruttore = None;
                    self.inizio_lavoro = None;
                    self.stato_lavoro.clear();
                    match esito {
                        Ok(_) => {
                            self.selezione = Selezione::Roadmap;
                        }
                        Err(e) => errori.push(e),
                    }
                    if let Err(e) = self.ricarica_tutto() {
                        errori.push(e.0);
                    }
                }
                Messaggio::Capito(esito) => {
                    self.in_corso = None;
                    self.inizio_lavoro = None;
                    if let Err(e) = esito {
                        errori.push(e);
                    }
                    if let Err(e) = self.ricarica() {
                        errori.push(e.0);
                    }
                }
                Messaggio::Archiviato(esito) => {
                    self.interruttore = None;
                    self.inizio_lavoro = None;
                    self.stato_lavoro.clear();
                    let (inviato, allegati) = match self.in_corso.take() {
                        Some(Lavoro::Chat { testo, allegati }) => (testo, allegati),
                        _ => (String::new(), Vec::new()),
                    };
                    match esito {
                        Ok(_voce) => {
                            self.errore_chat = None;
                            if let Err(e) = self.ricarica_tutto() {
                                errori.push(e.0);
                            }
                        }
                        Err(e) => {
                            self.testo_chat = inviato;
                            self.allegati_chat = allegati;
                            self.errore_chat = Some(e.clone());
                            errori.push(e);
                        }
                    }
                }
            }
        }
        errori
    }
}
