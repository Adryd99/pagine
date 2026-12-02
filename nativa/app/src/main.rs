//! Pagine: l'IDE in cui descrivi il software a parole.
//!
//! Un'app nativa: la finestra è disegnata con egui sopra wgpu, lo stesso strato
//! grafico di Ferro, e il motore delle pagine gira dentro lo stesso processo.

// In release non si apre la finestra nera della console.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod albero;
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
mod stato;
mod tema;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui::{self, Align2, CornerRadius, Margin, RichText, Stroke};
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
    errore: Option<(String, Instant)>,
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
            errore: None,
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
            Azione::CambiaTema | Azione::CambiaLingua | Azione::ChiudiProgetto => Ok(()),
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
                    ui.horizontal(|ui| {
                        if pulsante_pieno(ui, &tema, t("Nuovo progetto"), true).clicked() {
                            self.scegli_cartella_nuova(&ctx);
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
    }

    fn lavoro(&mut self, ui: &mut egui::Ui) {
        let tema = self.tema;
        let ctx = ui.ctx().clone();
        let mut azioni: Vec<Azione> = Vec::new();
        let Some(sessione) = self.sessione.as_mut() else { return };

        for errore in sessione.ricevi() {
            self.errore = Some((errore, Instant::now()));
        }
        // I file trascinati sulla finestra diventano allegati del prossimo messaggio.
        for caduto in ctx.input(|i| i.raw.dropped_files.clone()) {
            let percorso = caduto.path().to_path_buf();
            if percorso.is_file() && !sessione.allegati_chat.contains(&percorso) {
                sessione.allegati_chat.push(percorso);
            }
        }
        // Durante la build i tempi mostrati devono avanzare anche senza eventi.
        if sessione.avanzamento.is_some() {
            ctx.request_repaint_after(Duration::from_millis(250));
        }

        let pannello = egui::Frame::new().fill(tema.pannello);
        egui::Panel::left("striscia")
            .exact_size(48.0)
            .resizable(false)
            .frame(pannello.inner_margin(Margin::symmetric(6, 6)))
            .show(ui, |ui| albero::striscia(ui, &tema, sessione, &mut azioni));

        egui::Panel::left("albero").default_size(250.0).size_range(190.0..=420.0).frame(pannello.inner_margin(Margin::symmetric(0, 6))).show(
            ui,
            |ui| {
                egui::Panel::bottom("legenda")
                    .resizable(false)
                    .frame(egui::Frame::new().inner_margin(Margin::symmetric(4, 6)))
                    .show(ui, |ui| albero::legenda(ui, &tema));
                egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| albero::albero(ui, &tema, sessione, &mut azioni));
            },
        );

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
            Selezione::Mappa => mappa::mappa(ui, &tema, sessione, &mut azioni),
            Selezione::Valori => mappa::valori(ui, &tema, sessione, &mut azioni),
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
        let mut chiudi = false;
        egui::Area::new(egui::Id::unique("errore")).anchor(Align2::CENTER_BOTTOM, [0.0, -22.0]).order(egui::Order::Foreground).show(ctx, |ui| {
            egui::Frame::new()
                .fill(tema.fondo_errore)
                .stroke(Stroke::new(1.0, tema.errore))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    ui.set_max_width(560.0);
                    ui.horizontal(|ui| {
                        ui.add(egui::Label::new(RichText::new(&messaggio).color(tema.errore)).wrap());
                        if ui.add(egui::Button::new(RichText::new(t("Chiudi")).color(tema.errore).strong()).frame(false)).clicked() {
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
