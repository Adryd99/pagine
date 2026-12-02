//! Pagine: l'IDE in cui descrivi il software a parole.
//!
//! Un'app nativa: la finestra è disegnata con egui sopra wgpu, lo stesso strato
//! grafico di Ferro, e il motore delle pagine gira dentro lo stesso processo.

// In release non si apre la finestra nera della console.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod albero;
mod anteprima;
mod asset;
mod barra;
mod chat;
mod codice;
mod icone;
mod impostazioni;
#[cfg(feature = "istantanea")]
mod istantanea;
mod lingua;
mod mappa;
mod pagina;
mod pezzi;
mod roadmap;
mod stato;
mod tema;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui::{self, Align2, CornerRadius, Margin, RichText, Stroke};
use pagine_motore::agenti::agy_disponibile;
use pagine_motore::flusso::{prepara_importazione, rileva_progetto_esistente, OpzioniImportazione, RilevamentoCodice};
use pagine_motore::profili::nome_gioco_valido;
use pagine_motore::progetto::{crea_progetto, slug, Config, ConfigAgente, ConfigFerro};
use serde::{Deserialize, Serialize};

use lingua::{inglese, t, Lingua};
use pezzi::{pulsante, pulsante_pieno, riquadro, tenue, Azione};
use stato::{Lavoro, Selezione, Sessione};
use tema::Tema;

const MASSIMO_RECENTI: usize = 8;
const DURATA_ERRORE: Duration = Duration::from_secs(9);

/// Ciò che l'app ricorda tra un avvio e l'altro.
#[derive(Serialize, Deserialize)]
struct Memoria {
    scuro: bool,
    recenti: Vec<PathBuf>,
    ultimo: Option<PathBuf>,
    /// La lingua dell'interfaccia. Manca negli stati salvati da versioni precedenti: allora è l'italiano.
    #[serde(default)]
    lingua: Lingua,
}

impl Default for Memoria {
    fn default() -> Self {
        Memoria { scuro: true, recenti: Vec::new(), ultimo: None, lingua: Lingua::Italiano }
    }
}

/// Un progetto nuovo in preparazione: scelta la cartella, manca il motore di gioco.
struct Nuovo {
    cartella: PathBuf,
}

/// Un progetto di gioco già esistente che si sta importando in Pagine (con eventuale GDD).
struct Importazione {
    dir_codice: PathBuf,
    dir_progetto: PathBuf,
    stessa_cartella: bool,
    rilevamento: RilevamentoCodice,
    ferro_radice: Option<PathBuf>,
    tipo_agente: String,
    gdd_file: Option<String>,
    gdd_testo: String,
}

struct Opzioni {
    progetto: Option<PathBuf>,
    agente: Option<String>,
}

fn opzioni_da_riga() -> Opzioni {
    let mut o = Opzioni { progetto: None, agente: None };
    let mut argomenti = std::env::args().skip(1);
    while let Some(a) = argomenti.next() {
        match a.as_str() {
            "--progetto" => o.progetto = argomenti.next().map(PathBuf::from),
            "--agente" => o.agente = argomenti.next(),
            _ => {}
        }
    }
    o
}

struct App {
    memoria: Memoria,
    tema: Tema,
    sessione: Option<Sessione>,
    nuovo: Option<Nuovo>,
    importazione: Option<Importazione>,
    errore: Option<(String, Instant)>,
    /// L'avviso in basso è una buona notizia, non un errore.
    buona: bool,
    agente_forzato: Option<String>,
    #[cfg(feature = "istantanea")]
    istantanea: Option<istantanea::Istantanea>,
}

fn e_progetto(cartella: &Path) -> bool {
    cartella.join("progetto.json").exists()
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, opzioni: Opzioni) -> Self {
        let mut memoria: Memoria = cc.storage.and_then(|s| eframe::get_value(s, eframe::APP_KEY)).unwrap_or_default();
        memoria.recenti.retain(|r| e_progetto(r));
        lingua::imposta(memoria.lingua);
        let tema = Tema::di(memoria.scuro);
        tema.applica(&cc.egui_ctx);

        let mut app = App {
            memoria,
            tema,
            sessione: None,
            nuovo: None,
            importazione: None,
            errore: None,
            buona: false,
            agente_forzato: opzioni.agente,
            #[cfg(feature = "istantanea")]
            istantanea: istantanea::Istantanea::da_ambiente(),
        };
        // Nelle verifiche con immagine non si apre mai l'ultimo progetto della persona:
        // il copione potrebbe lanciare una build vera sul suo lavoro.
        #[cfg(feature = "istantanea")]
        if app.istantanea.is_some() && (opzioni.progetto.is_none() || app.agente_forzato.as_deref() != Some("finto")) {
            eprintln!("Verifica con immagine: servono --progetto <cartella> e --agente finto.");
            std::process::exit(2);
        }
        let da_aprire = opzioni.progetto.or_else(|| app.memoria.ultimo.clone());
        if let Some(cartella) = da_aprire.filter(|c| e_progetto(c)) {
            app.apri(&cartella, &cc.egui_ctx);
        }
        // Nelle verifiche si può scegliere tema, lingua e vista di partenza.
        #[cfg(feature = "istantanea")]
        {
            if let Ok(nome) = std::env::var("PAGINE_TEMA") {
                app.memoria.scuro = nome != "chiaro";
                app.tema = Tema::di(app.memoria.scuro);
                app.tema.applica(&cc.egui_ctx);
            }
            // PAGINE_LINGUA=en mette l'inglese, qualsiasi altro valore (it) l'italiano.
            if let Ok(nome) = std::env::var("PAGINE_LINGUA") {
                app.memoria.lingua = if nome == "en" { Lingua::Inglese } else { Lingua::Italiano };
                lingua::imposta(app.memoria.lingua);
            }
            let vista = app.istantanea.as_ref().and_then(|i| i.vista.clone());
            if let (Some(vista), Some(sessione)) = (vista, app.sessione.as_mut()) {
                let selezione = if vista == "valori" { Selezione::Valori } else { Selezione::Pagina(vista) };
                if let Err(e) = sessione.scegli(selezione) {
                    eprintln!("{e}");
                }
            }
        }
        app
    }

    fn mostra_errore(&mut self, messaggio: impl Into<String>) {
        self.errore = Some((messaggio.into(), Instant::now()));
        self.buona = false;
    }

    fn mostra_notizia(&mut self, messaggio: impl Into<String>) {
        self.errore = Some((messaggio.into(), Instant::now()));
        self.buona = true;
    }

    /// Salva in un file scelto dalla persona tutto ciò che è scritto a parole.
    fn esporta(&mut self) {
        let Some(s) = self.sessione.as_ref() else { return };
        let testo = match pagine_motore::esporta::esporta(&s.radice, inglese()) {
            Ok(testo) => testo,
            Err(e) => return self.mostra_errore(e.0),
        };
        let nome = s.radice.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "progetto".to_string());
        let scelto = rfd::FileDialog::new()
            .set_title(t("Esporta il progetto"))
            .set_file_name(format!("{nome}.md"))
            .add_filter("Markdown", &["md"])
            .save_file();
        let Some(file) = scelto else { return };
        match std::fs::write(&file, testo) {
            Ok(()) => self.mostra_notizia(if inglese() {
                format!("Project exported to {}", file.display())
            } else {
                format!("Progetto esportato in {}", file.display())
            }),
            Err(e) => self.mostra_errore(e.to_string()),
        }
    }

    fn apri(&mut self, cartella: &Path, ctx: &egui::Context) {
        match Sessione::apri(cartella, self.agente_forzato.clone()) {
            Ok(sessione) => {
                let radice = sessione.radice.clone();
                self.memoria.recenti.retain(|r| r != &radice);
                self.memoria.recenti.insert(0, radice.clone());
                self.memoria.recenti.truncate(MASSIMO_RECENTI);
                self.memoria.ultimo = Some(radice);
                ctx.send_viewport_cmd(egui::ViewportCommand::Title(format!("{} · Pagine", sessione.quadro.progetto.nome())));
                self.sessione = Some(sessione);
            }
            Err(e) => self.mostra_errore(if inglese() {
                format!("Cannot open the project: {e}")
            } else {
                format!("Non riesco ad aprire il progetto: {e}")
            }),
        }
    }

    fn chiudi(&mut self, ctx: &egui::Context) {
        self.sessione = None;
        self.memoria.ultimo = None;
        ctx.send_viewport_cmd(egui::ViewportCommand::Title("Pagine".to_string()));
    }

    fn scegli_e_apri(&mut self, ctx: &egui::Context) {
        if let Some(cartella) = rfd::FileDialog::new().set_title(t("Apri un progetto")).pick_folder() {
            if e_progetto(&cartella) {
                self.apri(&cartella, ctx);
            } else {
                self.mostra_errore(if inglese() {
                    format!("This folder has no progetto.json file:\n{}", cartella.display())
                } else {
                    format!("In questa cartella manca il file progetto.json:\n{}", cartella.display())
                });
            }
        }
    }

    fn scegli_cartella_nuova(&mut self, ctx: &egui::Context) {
        let scelta = rfd::FileDialog::new().set_title(t("Scegli o crea la cartella del nuovo progetto")).pick_folder();
        if let Some(cartella) = scelta {
            if e_progetto(&cartella) {
                self.apri(&cartella, ctx);
            } else {
                self.nuovo = Some(Nuovo { cartella });
            }
        }
    }

    fn scegli_cartella_importazione(&mut self) {
        let scelta = rfd::FileDialog::new().set_title(t("Scegli la cartella del codice esistente")).pick_folder();
        let Some(cartella) = scelta else { return };
        match rileva_progetto_esistente(&cartella) {
            Ok(rilevamento) => {
                let ferro_radice = rilevamento.ferro_radice.as_ref().map(PathBuf::from);
                let tipo_agente = if agy_disponibile() { "agy".to_string() } else { "claude".to_string() };
                self.importazione = Some(Importazione {
                    dir_progetto: cartella.clone(),
                    dir_codice: cartella,
                    stessa_cartella: true,
                    rilevamento,
                    ferro_radice,
                    tipo_agente,
                    gdd_file: None,
                    gdd_testo: String::new(),
                });
            }
            Err(e) => self.mostra_errore(e.0),
        }
    }

    fn avvia_importazione(&mut self, imp: Importazione, ctx: &egui::Context) {
        let mut motore = imp.rilevamento.motore.clone();
        let ferro = match (&imp.ferro_radice, &imp.rilevamento.ferro_gioco) {
            (Some(radice), Some(gioco)) => Some(ConfigFerro {
                radice: radice.to_string_lossy().replace('\\', "/"),
                gioco: gioco.clone(),
            }),
            (Some(radice), None) => {
                let mut gioco = slug(&imp.rilevamento.nome);
                if !nome_gioco_valido(&gioco) {
                    gioco = format!("gioco_{gioco}").trim_end_matches('_').to_string();
                }
                if motore == "codice" {
                    motore = "ferro".to_string();
                }
                Some(ConfigFerro { radice: radice.to_string_lossy().replace('\\', "/"), gioco })
            }
            _ => None,
        };
        let dir_progetto = if imp.stessa_cartella { imp.dir_codice.clone() } else { imp.dir_progetto };
        let gdd = (!imp.gdd_testo.trim().is_empty()).then_some(imp.gdd_testo);

        match prepara_importazione(&OpzioniImportazione {
            dir_codice: imp.dir_codice,
            dir_progetto,
            motore,
            ferro,
            tipo_agente: imp.tipo_agente,
            gdd,
        }) {
            Ok(radice) => {
                self.importazione = None;
                self.apri(&radice, ctx);
                if let Some(sessione) = self.sessione.as_mut() {
                    sessione.avvia(Lavoro::AnalizzaCodice, ctx);
                }
            }
            Err(e) => self.mostra_errore(e.0),
        }
    }

    /// Crea il progetto con il motore scelto e lo apre.
    fn crea(&mut self, cartella: &Path, motore: &str, ctx: &egui::Context) {
        let mut config = Config { motore: Some(motore.to_string()), ..Default::default() };
        if motore == "ferro" {
            let Some(radice_ferro) = rfd::FileDialog::new().set_title(t("Dove si trova Ferro?")).pick_folder() else { return };
            if !radice_ferro.join("crates").join("ferro_app").exists() {
                self.mostra_errore(if inglese() {
                    format!("This does not look like Ferro: there is no crates/ferro_app in this folder.\n{}", radice_ferro.display())
                } else {
                    format!("Non sembra Ferro: in questa cartella non trovo crates/ferro_app.\n{}", radice_ferro.display())
                });
                return;
            }
            let mut gioco = slug(&cartella.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
            if !nome_gioco_valido(&gioco) {
                gioco = format!("gioco_{gioco}").trim_end_matches('_').to_string();
            }
            config.ferro = Some(ConfigFerro { radice: radice_ferro.to_string_lossy().replace('\\', "/"), gioco });
        }
        if motore == "prova" {
            config.agente = Some(ConfigAgente { tipo: Some("finto".to_string()), ..Default::default() });
        }
        match crea_progetto(cartella, config) {
            Ok(radice) => {
                self.nuovo = None;
                self.apri(&radice, ctx);
            }
            Err(e) => self.mostra_errore(e.0),
        }
    }

    fn esegui(&mut self, azione: Azione, ctx: &egui::Context) {
        if let Azione::CambiaTema = azione {
            self.memoria.scuro = !self.memoria.scuro;
            self.tema = Tema::di(self.memoria.scuro);
            self.tema.applica(ctx);
            return;
        }
        if let Azione::CambiaLingua = azione {
            self.memoria.lingua = match self.memoria.lingua {
                Lingua::Italiano => Lingua::Inglese,
                Lingua::Inglese => Lingua::Italiano,
            };
            lingua::imposta(self.memoria.lingua);
            return;
        }
        if let Azione::ChiudiProgetto = azione {
            self.chiudi(ctx);
            return;
        }
        if let Azione::Esporta = azione {
            self.esporta();
            return;
        }
        let Some(s) = self.sessione.as_mut() else { return };
        let esito = match azione {
            Azione::Scegli(selezione) => s.scegli(selezione),
            Azione::Salva => s.salva_pagina(),
            Azione::ChiediElimina(id) => {
                s.da_eliminare = Some(id);
                Ok(())
            }
            Azione::NonEliminare => {
                s.da_eliminare = None;
                Ok(())
            }
            Azione::Elimina(id) => {
                s.da_eliminare = None;
                s.elimina_pagina(&id)
            }
            Azione::Capisci(id) => {
                s.avvia(Lavoro::Capisci(id), ctx);
                Ok(())
            }
            Azione::Conferma(id) => s.conferma(&id),
            Azione::Provata(id) => s.segna_provata(&id),
            Azione::Valore { pagina, chiave, valore } => s.imposta_valore(&pagina, &chiave, valore),
            Azione::Build => {
                s.build_solo = None;
                s.avvia(Lavoro::Build, ctx);
                Ok(())
            }
            Azione::BuildPagina(id) => {
                s.build_solo = Some(id);
                s.avvia(Lavoro::Build, ctx);
                Ok(())
            }
            Azione::Documento { id, documento } => s.imposta_documento(&id, documento),
            Azione::Chat(testo) => {
                // Gli allegati in attesa partono con il messaggio.
                let allegati = std::mem::take(&mut s.allegati_chat);
                s.avvia(Lavoro::Chat { testo, allegati }, ctx);
                Ok(())
            }
            Azione::AnnullaChat(id) => s.annulla_chat(&id),
            Azione::RispondiPagina(id) => match s.rispondi_pagina(&id) {
                Ok(true) => {
                    // Con le risposte nella pagina, il riepilogo si rifà da solo.
                    s.avvia(Lavoro::Capisci(id), ctx);
                    Ok(())
                }
                Ok(false) => Ok(()),
                Err(e) => Err(e),
            },
            Azione::InterrompiBuild => {
                s.interrompi_build();
                Ok(())
            }
            Azione::ApriFileBuild(percorso) => s.apri_file_build(&percorso),
            Azione::ApriImpostazioni => s.apri_impostazioni(),
            Azione::SalvaImpostazioni => s.salva_impostazioni(),
            Azione::ChiudiImpostazioni => {
                s.impostazioni = None;
                Ok(())
            }
            Azione::InitGdd(testo) => {
                s.avvia(Lavoro::InitGdd(testo), ctx);
                Ok(())
            }
            Azione::ImportaFileGdd => {
                if let Some(file) = rfd::FileDialog::new()
                    .set_title(t("Importa file GDD (.md / .txt)…"))
                    .add_filter("Document Design", &["md", "txt"])
                    .pick_file()
                {
                    match std::fs::read_to_string(&file) {
                        Ok(testo) => {
                            s.bozza_gdd = testo;
                            Ok(())
                        }
                        Err(e) => Err(pagine_motore::Errore(e.to_string())),
                    }
                } else {
                    Ok(())
                }
            }
            Azione::ProgettaGddInChat => {
                let prompt = pagine_motore::flusso::prompt_gdd_guidato(&s.quadro.progetto.nome());
                s.avvia(Lavoro::Chat { testo: prompt, allegati: Vec::new() }, ctx);
                Ok(())
            }
            Azione::RigeneraRoadmap => {
                s.avvia(Lavoro::RigeneraRoadmap, ctx);
                Ok(())
            }
            Azione::StatoTraguardo { id, stato } => s.imposta_stato_traguardo(&id, stato),
            Azione::LavoraSuTraguardo { id, titolo } => {
                s.traguardo_attivo = Some((id, titolo.clone()));
                if s.testo_chat.trim().is_empty() {
                    s.testo_chat = if inglese() {
                        format!("Implement roadmap goal: {titolo}")
                    } else {
                        format!("Implementiamo il traguardo: {titolo}")
                    };
                }
                Ok(())
            }
            Azione::SganciaTraguardo => {
                s.traguardo_attivo = None;
                Ok(())
            }
            Azione::BuildDiff => {
                s.avvia(Lavoro::BuildDiff, ctx);
                Ok(())
            }
            Azione::AnalizzaCodice => {
                if !s.bozza_gdd.trim().is_empty() && s.quadro.gdd.as_deref() != Some(s.bozza_gdd.trim()) {
                    let _ = pagine_motore::roadmap::salva_gdd(&s.radice, &s.bozza_gdd);
                }
                s.avvia(Lavoro::AnalizzaCodice, ctx);
                Ok(())
            }
            Azione::ImportaModello3d => {
                if let Some(file) = s.bozza_modello.file_origine.clone() {
                    let nome = (!s.bozza_modello.nome.trim().is_empty()).then(|| s.bozza_modello.nome.clone());
                    let pag = (!s.bozza_modello.pagina.trim().is_empty()).then(|| s.bozza_modello.pagina.clone());
                    let note = s.bozza_modello.note.clone();
                    let es = pagine_motore::asset::importa_modello_3d(
                        &s.radice,
                        &file,
                        nome.as_deref(),
                        pag.as_deref(),
                        &note,
                    );
                    match es {
                        Ok(_) => {
                            s.bozza_modello = stato::BozzaModello3d::default();
                            s.ricarica()
                        }
                        Err(e) => Err(e),
                    }
                } else {
                    Ok(())
                }
            }
            Azione::EliminaAsset(id) => {
                pagine_motore::asset::elimina_asset(&s.radice, &id).and_then(|()| s.ricarica())
            }
            Azione::GeneraKimodo => {
                let b = &s.bozza_kimodo;
                let req = pagine_motore::asset::RichiestaKimodo {
                    nome: b.nome.clone(),
                    prompt: b.prompt.clone(),
                    durata_secondi: b.durata_secondi,
                    passi: b.passi,
                    seme: b.seme,
                    backend: b.backend.clone(),
                    esporta_fbx: b.esporta_fbx,
                    modello_asset: (!b.modello_asset.trim().is_empty()).then(|| b.modello_asset.clone()),
                    pagina: (!b.pagina.trim().is_empty()).then(|| b.pagina.clone()),
                    note: b.note.clone(),
                };
                s.accoda_kimodo(req, ctx);
                Ok(())
            }
            Azione::AccodaBatchKimodo => {
                let testo = s.bozza_batch_kimodo.clone();
                match s.accoda_batch_kimodo(&testo, ctx) {
                    Ok(_) => {
                        s.bozza_batch_kimodo.clear();
                        Ok(())
                    }
                    Err(e) => Err(e),
                }
            }
            Azione::InterrompiKimodo => {
                s.interrompi_kimodo();
                Ok(())
            }
            Azione::RimuoviDaCodaKimodo(idx) => {
                if idx < s.coda_kimodo.len() {
                    s.coda_kimodo.remove(idx);
                    s.kimodo_totali = s.kimodo_totali.saturating_sub(1);
                }
                Ok(())
            }
            Azione::ConfiguraCartellaKimodo => {
                if let Some(dir) = rfd::FileDialog::new()
                    .set_title(t("Scegli la cartella di NVIDIA Kimodo (kimodo.cpp o kimodo)"))
                    .pick_folder()
                {
                    let mut cfg = s.quadro.progetto.config.kimodo.clone().unwrap_or_default();
                    cfg.radice = Some(dir.to_string_lossy().replace('\\', "/"));
                    cfg.backend = Some(s.bozza_kimodo.backend.clone());
                    cfg.passi = Some(s.bozza_kimodo.passi);
                    cfg.esporta_fbx = s.bozza_kimodo.esporta_fbx;
                    pagine_motore::asset::salva_config_kimodo(&s.radice, cfg).and_then(|()| s.ricarica())
                } else {
                    Ok(())
                }
            }
            Azione::IntegraAssetInChat(id) => {
                if let Some(voce) = s.quadro.catalogo_asset.voce(&id) {
                    s.testo_chat = pagine_motore::asset::prompt_integrazione_asset(voce);
                }
                Ok(())
            }
            Azione::IntegraAssetSelezionati => {
                let scelte: Vec<&pagine_motore::asset::VoceAsset> = s
                    .quadro
                    .catalogo_asset
                    .voci
                    .iter()
                    .filter(|v| s.asset_selezionati.contains(&v.id))
                    .collect();
                if !scelte.is_empty() {
                    s.testo_chat = pagine_motore::asset::prompt_integrazione_multipla(&scelte);
                    s.asset_selezionati.clear();
                }
                Ok(())
            }
            Azione::AnteprimaAnimazione(id) => s.apri_anteprima(&id),
            Azione::AllineaSnapshot => s.allinea_snapshot(),
            Azione::CambiaTema | Azione::CambiaLingua | Azione::ChiudiProgetto | Azione::Esporta => Ok(()),
        };
        if let Err(e) = esito {
            self.mostra_errore(e.0);
        }
    }

    // ---------------------------------------------------------------- schermate

    fn benvenuto(&mut self, ui: &mut egui::Ui) {
        let tema = self.tema;
        let ctx = ui.ctx().clone();
        egui::CentralPanel::default().frame(egui::Frame::new().fill(tema.carta)).show(ui, |ui| {
            let larghezza = 520.0_f32.min(ui.available_width() - 40.0);
            ui.add_space((ui.available_height() * 0.22).max(20.0));
            ui.vertical_centered(|ui| {
                ui.set_width(larghezza);
                ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.label(RichText::new("Pagine").size(34.0).strong());
                    ui.label(RichText::new(t("Descrivi il software a parole. Gli agenti lo trasformano in codice.")).color(tema.tenue).size(15.0));
                    ui.add_space(22.0);
                    ui.horizontal_wrapped(|ui| {
                        if pulsante_pieno(ui, &tema, t("Nuovo progetto"), true).clicked() {
                            self.scegli_cartella_nuova(&ctx);
                        }
                        if pulsante(ui, t("Importa progetto esistente…"), true).clicked() {
                            self.scegli_cartella_importazione();
                        }
                        if pulsante(ui, t("Apri un progetto…"), true).clicked() {
                            self.scegli_e_apri(&ctx);
                        }
                    });
                    ui.add_space(30.0);
                    ui.label(RichText::new(t("PROGETTI RECENTI")).color(tema.tenue).size(11.5).strong());
                    ui.add_space(4.0);
                    if self.memoria.recenti.is_empty() {
                        tenue(ui, &tema, t("Ancora nessun progetto aperto."));
                    }
                    let mut da_aprire = None;
                    for cartella in &self.memoria.recenti {
                        let nome = pagine_motore::progetto::leggi_config(cartella)
                            .ok()
                            .and_then(|c| c.nome)
                            .unwrap_or_else(|| cartella.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
                        let risposta = egui::Frame::new()
                            .fill(tema.scheda)
                            .stroke(Stroke::new(1.0, tema.bordo))
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(Margin::symmetric(14, 9))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(RichText::new(nome).strong());
                                ui.add(egui::Label::new(RichText::new(cartella.display().to_string()).color(tema.tenue).size(12.0)).truncate());
                            })
                            .response
                            .interact(egui::Sense::click())
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        if risposta.clicked() {
                            da_aprire = Some(cartella.clone());
                        }
                        ui.add_space(2.0);
                    }
                    if let Some(cartella) = da_aprire {
                        self.apri(&cartella, &ctx);
                    }
                });
            });
        });

        // La scelta del motore di gioco, per un progetto nuovo.
        if let Some(cartella) = self.nuovo.as_ref().map(|n| n.cartella.clone()) {
            let mut scelta: Option<&str> = None;
            let mut annulla = false;
            egui::Window::new(t("Nuovo progetto"))
                // L'identità della finestra non dipende dalla lingua.
                .id(egui::Id::unique("Nuovo progetto"))
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                .show(&ctx, |ui| {
                    ui.set_width(420.0);
                    tenue(ui, &tema, cartella.display().to_string());
                    ui.add_space(6.0);
                    ui.label(RichText::new(t("Con quale motore di gioco?")).strong());
                    ui.add_space(4.0);
                    for (motore, nome, nota) in [
                        ("ferro", "Ferro", t("Il tuo engine in Rust. Ti chiederò dove si trova.")),
                        ("node", "JavaScript", t("Per prove veloci senza engine. Richiede Node installato.")),
                        ("prova", t("Prova"), t("Nessun linguaggio e nessun modello: per provare l'app.")),
                    ] {
                        ui.horizontal(|ui| {
                            if ui.add_sized([110.0, 28.0], egui::Button::new(nome)).clicked() {
                                scelta = Some(motore);
                            }
                            tenue(ui, &tema, nota);
                        });
                    }
                    ui.add_space(6.0);
                    if pezzi::pulsante_nudo(ui, &tema, t("Annulla")).clicked() {
                        annulla = true;
                    }
                });
            if let Some(motore) = scelta {
                self.crea(&cartella, motore, &ctx);
            }
            if annulla {
                self.nuovo = None;
            }
        }

        // Procedura guidata per importare un progetto di gioco già esistente (+ GDD opzionale).
        if self.importazione.is_some() {
            let mut conferma = false;
            let mut annulla = false;
            let mut errore_locale: Option<String> = None;

            if let Some(imp) = self.importazione.as_mut() {
                egui::Window::new(t("Importa progetto esistente"))
                    .id(egui::Id::unique("Importa progetto esistente"))
                    .collapsible(false)
                    .resizable(false)
                    .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                    .show(&ctx, |ui| {
                        ui.set_width(540.0);
                        tenue(
                            ui,
                            &tema,
                            t("Collega un gioco già in sviluppo: l'AI leggerà il codice (in sola lettura) per estrarre le pagine in linguaggio umano e lo stato della roadmap."),
                        );
                        ui.add_space(8.0);

                        // 1. Cartella codice e rilevamento automatico
                        riquadro(ui, tema.incavo, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(t("Cartella del codice:")).strong());
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(imp.dir_codice.display().to_string()).color(tema.tenue).size(12.0),
                                    )
                                    .truncate(),
                                );
                            });
                            ui.horizontal_wrapped(|ui| {
                                pezzi::chip(ui, &imp.rilevamento.linguaggio, tema.accento);
                                tenue(
                                    ui,
                                    &tema,
                                    if inglese() {
                                        format!("{} source files found", imp.rilevamento.file_trovati)
                                    } else {
                                        format!("{} file sorgenti trovati", imp.rilevamento.file_trovati)
                                    },
                                );
                            });
                            if let Some(fr) = &imp.ferro_radice {
                                tenue(
                                    ui,
                                    &tema,
                                    if inglese() {
                                        format!("Ferro engine: {}", fr.display())
                                    } else {
                                        format!("Engine Ferro: {}", fr.display())
                                    },
                                );
                            } else if imp.rilevamento.linguaggio.contains("Rust") {
                                ui.add_space(4.0);
                                if pulsante(ui, t("Collega cartella di Ferro (opzionale)…"), true).clicked() {
                                    if let Some(radice_ferro) = rfd::FileDialog::new().set_title(t("Dove si trova Ferro?")).pick_folder() {
                                        if radice_ferro.join("crates").join("ferro_app").exists() {
                                            imp.ferro_radice = Some(radice_ferro);
                                        } else {
                                            errore_locale = Some(if inglese() {
                                                format!("No crates/ferro_app found in {}", radice_ferro.display())
                                            } else {
                                                format!("Non trovo crates/ferro_app in {}", radice_ferro.display())
                                            });
                                        }
                                    }
                                }
                            }
                        });

                        ui.add_space(8.0);

                        // 2. Scelta agente
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(t("Agente")).strong());
                            ui.add_space(6.0);
                            let etichetta_agente = match imp.tipo_agente.as_str() {
                                "agy" => "Antigravity (agy)",
                                "claude" => "Claude Code",
                                _ => t("Finto"),
                            };
                            egui::ComboBox::from_id_salt("import-tipo-agente")
                                .width(200.0)
                                .selected_text(etichetta_agente)
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(&mut imp.tipo_agente, "agy".to_string(), "Antigravity (agy)");
                                    ui.selectable_value(&mut imp.tipo_agente, "claude".to_string(), "Claude Code");
                                    ui.selectable_value(&mut imp.tipo_agente, "finto".to_string(), t("Finto"));
                                });
                        });

                        ui.add_space(8.0);

                        // 3. Document Design (GDD) opzionale
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(t("Document Design (GDD) — opzionale")).strong());
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if pulsante(ui, t("Scegli file GDD (.md / .txt)…"), true).clicked() {
                                    if let Some(file) = rfd::FileDialog::new()
                                        .set_title(t("Importa file GDD (.md / .txt)…"))
                                        .add_filter("Document Design", &["md", "txt"])
                                        .pick_file()
                                    {
                                        match std::fs::read_to_string(&file) {
                                            Ok(testo) => {
                                                imp.gdd_testo = testo;
                                                imp.gdd_file = file
                                                    .file_name()
                                                    .map(|n| n.to_string_lossy().into_owned());
                                            }
                                            Err(e) => errore_locale = Some(e.to_string()),
                                        }
                                    }
                                }
                            });
                        });
                        if let Some(nome) = &imp.gdd_file {
                            tenue(
                                ui,
                                &tema,
                                if inglese() {
                                    format!("Loaded GDD: {nome}")
                                } else {
                                    format!("GDD caricato: {nome}")
                                },
                            );
                        }
                        ui.add(
                            egui::TextEdit::multiline(&mut imp.gdd_testo)
                                .desired_width(f32::INFINITY)
                                .desired_rows(5)
                                .hint_text(t("Incolla qui il GDD oppure caricalo da file: servirà a calcolare subito cosa è già completato nel codice e cosa manca.")),
                        );

                        ui.add_space(8.0);

                        // 4. Dove salvare i file di Pagine
                        ui.checkbox(&mut imp.stessa_cartella, t("Salva le pagine nella stessa cartella del gioco"));
                        if !imp.stessa_cartella {
                            ui.horizontal(|ui| {
                                if pulsante(ui, t("Scegli cartella Pagine…"), true).clicked() {
                                    if let Some(c) = rfd::FileDialog::new()
                                        .set_title(t("Scegli o crea la cartella del nuovo progetto"))
                                        .pick_folder()
                                    {
                                        imp.dir_progetto = c;
                                    }
                                }
                                tenue(ui, &tema, imp.dir_progetto.display().to_string());
                            });
                        }

                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            let pronto = imp.rilevamento.file_trovati > 0;
                            if pulsante_pieno(ui, &tema, t("Importa ed estrai dal codice →"), pronto).clicked() {
                                conferma = true;
                            }
                            if pulsante(ui, t("Annulla"), true).clicked() {
                                annulla = true;
                            }
                        });
                    });
            }

            if let Some(err) = errore_locale {
                self.mostra_errore(err);
            }
            if conferma {
                if let Some(imp) = self.importazione.take() {
                    self.avvia_importazione(imp, &ctx);
                }
            } else if annulla {
                self.importazione = None;
            }
        }
    }

    fn lavoro(&mut self, ui: &mut egui::Ui) {
        let tema = self.tema;
        let ctx = ui.ctx().clone();
        let mut azioni: Vec<Azione> = Vec::new();
        let Some(sessione) = self.sessione.as_mut() else { return };

        for errore in sessione.ricevi() {
            self.errore = Some((errore, Instant::now()));
            self.buona = false;
        }
        // Fa partire automaticamente la prossima animazione Kimodo in coda appena la GPU si libera.
        sessione.avanza_coda_kimodo(&ctx);
        // I file trascinati sulla finestra: se siamo nella sezione Asset 3D e sono modelli 3D, preparali per l'importazione;
        // altrimenti diventano allegati del prossimo messaggio in chat.
        for caduto in ctx.input(|i| i.raw.dropped_files.clone()) {
            let percorso = caduto.path().to_path_buf();
            if !percorso.is_file() {
                continue;
            }
            let est = percorso.extension().and_then(|e| e.to_str()).map(|s| s.to_ascii_lowercase()).unwrap_or_default();
            if sessione.selezione == Selezione::Asset && pagine_motore::asset::ESTENSIONI_MODELLI_3D.contains(&est.as_str()) {
                if let Some(stem) = percorso.file_stem().and_then(|s| s.to_str()) {
                    sessione.bozza_modello.nome = stem.to_string();
                }
                sessione.bozza_modello.file_origine = Some(percorso);
            } else if !sessione.allegati_chat.contains(&percorso) {
                sessione.allegati_chat.push(percorso);
            }
        }
        // Preview 3D animata a 60 FPS nella vista Asset 3D; altrimenti aggiornamento cronometri a 400ms.
        let anteprima_attiva = sessione.selezione == Selezione::Asset
            && sessione.anteprima.as_ref().map(|a| a.in_riproduzione).unwrap_or(false);
        if anteprima_attiva {
            ctx.request_repaint_after(Duration::from_millis(16));
        } else if sessione.avanzamento.is_some() || sessione.in_corso.is_some() || sessione.kimodo_attivo.is_some() {
            ctx.request_repaint_after(Duration::from_millis(400));
        }

        let pannello = egui::Frame::new().fill(tema.pannello);
        egui::Panel::left("striscia")
            .exact_size(48.0)
            .resizable(false)
            .frame(pannello.inner_margin(Margin::symmetric(6, 6)))
            .show(ui, |ui| albero::striscia(ui, &tema, sessione, &mut azioni));

        egui::Panel::left("albero")
            .default_size(260.0)
            .size_range(200.0..=440.0)
            .frame(pannello.inner_margin(Margin::symmetric(0, 6)))
            .show(ui, |ui| {
                let selezione_corrente = sessione.selezione.clone();
                egui::Panel::bottom("legenda")
                    .resizable(false)
                    .frame(egui::Frame::new().inner_margin(Margin::symmetric(4, 6)))
                    .show(ui, |ui| match selezione_corrente {
                        Selezione::Asset => albero::legenda_asset(ui, &tema),
                        Selezione::Build => albero::legenda_codice(ui, &tema),
                        _ => albero::legenda(ui, &tema),
                    });
                egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| match selezione_corrente {
                    Selezione::Asset => albero::albero_asset(ui, &tema, sessione, &mut azioni),
                    Selezione::Build => albero::albero_codice(ui, &tema, sessione, &mut azioni),
                    _ => albero::albero(ui, &tema, sessione, &mut azioni),
                });
            });

        egui::Panel::right("chat")
            .default_size(350.0)
            .size_range(280.0..=560.0)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(tema.carta).inner_margin(Margin::same(10)))
            .show(ui, |ui| chat::chat(ui, &tema, sessione, &mut azioni));

        egui::Panel::top("build")
            .resizable(false)
            .frame(egui::Frame::new().fill(tema.scheda).inner_margin(Margin::symmetric(6, 7)))
            .show(ui, |ui| barra::barra(ui, &tema, sessione, &mut azioni));

        egui::CentralPanel::default().frame(egui::Frame::new().fill(tema.carta)).show(ui, |ui| match sessione.selezione {
            Selezione::Roadmap => roadmap::vista(ui, &tema, sessione, &mut azioni),
            Selezione::Mappa => mappa::mappa(ui, &tema, sessione, &mut azioni),
            Selezione::Valori => mappa::valori(ui, &tema, sessione, &mut azioni),
            Selezione::Asset => asset::vista(ui, &tema, sessione, &mut azioni),
            Selezione::Build => codice::vista(ui, &tema, sessione, &mut azioni),
            Selezione::Pagina(_) | Selezione::Nuova(_) => pagina::pagina(ui, &tema, sessione, &mut azioni),
        });

        // La conferma prima di eliminare una pagina.
        if let Some(id) = sessione.da_eliminare.clone() {
            egui::Window::new(t("Eliminare la pagina?"))
                .id(egui::Id::unique("Eliminare la pagina?"))
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                .show(&ctx, |ui| {
                    ui.set_width(380.0);
                    ui.label(RichText::new(&id).strong());
                    tenue(ui, &tema, t("Alla prossima build verrà cancellato anche il suo codice."));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if pulsante_pieno(ui, &tema, t("Elimina"), true).clicked() {
                            azioni.push(Azione::Elimina(id.clone()));
                        }
                        if pulsante(ui, t("Annulla"), true).clicked() {
                            azioni.push(Azione::NonEliminare);
                        }
                    });
                });
        }

        impostazioni::finestra(&ctx, &tema, sessione, &mut azioni);

        for azione in azioni {
            self.esegui(azione, &ctx);
        }
    }

    fn avviso_errore(&mut self, ctx: &egui::Context) {
        let Some((messaggio, quando)) = self.errore.clone() else { return };
        if quando.elapsed() > DURATA_ERRORE {
            self.errore = None;
            return;
        }
        let tema = self.tema;
        let (colore, fondo) = if self.buona { (tema.bene, tema.pannello) } else { (tema.errore, tema.fondo_errore) };
        let mut chiudi = false;
        egui::Area::new(egui::Id::unique("errore")).anchor(Align2::CENTER_BOTTOM, [0.0, -22.0]).order(egui::Order::Foreground).show(ctx, |ui| {
            egui::Frame::new()
                .fill(fondo)
                .stroke(Stroke::new(1.0, colore))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    ui.set_max_width(560.0);
                    ui.horizontal(|ui| {
                        ui.add(egui::Label::new(RichText::new(&messaggio).color(colore)).wrap());
                        if ui.add(egui::Button::new(RichText::new(t("Chiudi")).color(colore).strong()).frame(false)).clicked() {
                            chiudi = true;
                        }
                    });
                });
        });
        if chiudi {
            self.errore = None;
        }
        // Serve un nuovo disegno per farlo sparire da solo.
        ctx.request_repaint_after(Duration::from_millis(500));
    }
}

#[cfg(feature = "istantanea")]
impl App {
    /// Esegue il copione di verifica, un passo alla volta, poi fa la foto.
    fn recita(&mut self, ctx: &egui::Context) {
        let occupato = self.sessione.as_ref().map(|s| s.in_corso.is_some()).unwrap_or(false);
        // Due passi si possono fare anche a lavori in corso: aspettare, e interrompere la build.
        let passo = match self.istantanea.as_mut() {
            Some(i) if i.in_pausa() => None,
            Some(i)
                if !occupato
                    || i.copione.front().map(|p| ["attendi", "interrompi", "risposta", "rispondi-pagina", "conferma"].iter().any(|n| p.starts_with(n))).unwrap_or(false) =>
            {
                i.copione.pop_front()
            }
            _ => None,
        };
        if let Some(passo) = passo {
            let (nome, resto) = passo.split_once(':').unwrap_or((passo.as_str(), ""));
            let resto = resto.trim().to_string();
            let azione = match nome {
                "apri" => Some(Azione::Scegli(Selezione::Pagina(resto))),
                "valori" => Some(Azione::Scegli(Selezione::Valori)),
                "mappa" => Some(Azione::Scegli(Selezione::Mappa)),
                "chiudi" => Some(Azione::ChiudiProgetto),
                "impostazioni" => Some(Azione::ApriImpostazioni),
                "sezione-build" => Some(Azione::Scegli(Selezione::Build)),
                "apri-file" => Some(Azione::ApriFileBuild(resto)),
                "interrompi" => Some(Azione::InterrompiBuild),
                "documento" => Some(Azione::Documento { id: resto, documento: true }),
                "costruisci-pagina" => Some(Azione::BuildPagina(resto)),
                // allega:<percorso di un file>
                "allega" => {
                    if let Some(s) = self.sessione.as_mut() {
                        s.allegati_chat.push(PathBuf::from(&resto));
                    }
                    None
                }
                "rispondi-pagina" => Some(Azione::RispondiPagina(resto)),
                // risposta:<chiave della casella>=<testo>
                "risposta" => {
                    if let (Some((chiave, testo)), Some(s)) = (resto.split_once('='), self.sessione.as_mut()) {
                        s.risposte.insert(chiave.to_string(), testo.to_string());
                    }
                    None
                }
                "salva-impostazioni" => Some(Azione::SalvaImpostazioni),
                "tema" => Some(Azione::CambiaTema),
                "lingua" => Some(Azione::CambiaLingua),
                "capisci" => Some(Azione::Capisci(resto)),
                "conferma" => Some(Azione::Conferma(resto)),
                "provata" => Some(Azione::Provata(resto)),
                "build" => Some(Azione::Build),
                "chat" => Some(Azione::Chat(resto.replace("\\n", "\n"))),
                "attendi" => {
                    if let (Ok(ms), Some(i)) = (resto.parse::<u64>(), self.istantanea.as_mut()) {
                        i.pausa(ms);
                    }
                    None
                }
                "auto" => {
                    if let Some(s) = self.sessione.as_mut() {
                        s.conferma_da_solo = true;
                    }
                    None
                }
                "valore" => {
                    let parti: Vec<&str> = resto.split('|').collect();
                    match parti.as_slice() {
                        [pagina, chiave, numero] => numero.parse().ok().map(|valore| Azione::Valore {
                            pagina: pagina.to_string(),
                            chiave: chiave.to_string(),
                            valore,
                        }),
                        _ => None,
                    }
                }
                _ => {
                    eprintln!("Passo sconosciuto nel copione: {passo}");
                    None
                }
            };
            if let Some(azione) = azione {
                self.esegui(azione, ctx);
            }
        }
        if let Some((messaggio, _)) = &self.errore {
            eprintln!("ERRORE MOSTRATO: {messaggio}");
        }
        let occupato = self.sessione.as_ref().map(|s| s.in_corso.is_some()).unwrap_or(false);
        if let Some(i) = self.istantanea.as_mut() {
            i.avanza(ctx, occupato);
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if self.sessione.is_some() {
            self.lavoro(ui);
        } else {
            self.benvenuto(ui);
        }
        let ctx = ui.ctx().clone();
        self.avviso_errore(&ctx);
        #[cfg(feature = "istantanea")]
        self.recita(&ctx);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        // Le verifiche con immagine non devono cambiare i progetti recenti né il tema di chi usa l'app.
        #[cfg(feature = "istantanea")]
        if self.istantanea.is_some() {
            return;
        }
        eframe::set_value(storage, eframe::APP_KEY, &self.memoria);
    }
}

/// L'icona della finestra, la stessa dell'eseguibile.
fn icona() -> egui::IconData {
    eframe::icon_data::from_png_bytes(include_bytes!("../risorse/icona.png")).unwrap_or_default()
}

fn main() -> eframe::Result {
    let opzioni = opzioni_da_riga();
    let finestra = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Pagine")
            .with_icon(icona())
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([900.0, 600.0]),
        ..Default::default()
    };
    eframe::run_native("Pagine", finestra, Box::new(move |cc| Ok(Box::new(App::new(cc, opzioni)))))
}

// Un riquadro usato solo qui sopra non deve far lamentare il compilatore se resta inutilizzato altrove.
#[allow(dead_code)]
fn _usa(ui: &mut egui::Ui, tema: &Tema) {
    riquadro(ui, tema.incavo, |_| {});
}
