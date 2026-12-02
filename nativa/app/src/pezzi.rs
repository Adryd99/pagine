//! Piccoli pezzi condivisi dalle viste: schede, pulsanti, etichette, azioni.

use eframe::egui::{self, Color32, CornerRadius, Margin, Response, RichText, Stroke, Ui};
use pagine_motore::blocco::Stato;
use pagine_motore::roadmap::StatoTraguardo;

use crate::lingua::t;
use crate::stato::Selezione;
use crate::tema::{tenue_di, Tema};

/// Ciò che una vista chiede di fare. L'app lo esegue dopo aver disegnato tutto.
pub enum Azione {
    Scegli(Selezione),
    Salva,
    ChiediElimina(String),
    Elimina(String),
    NonEliminare,
    Capisci(String),
    Conferma(String),
    Provata(String),
    Valore { pagina: String, chiave: String, valore: f64 },
    Build,
    Chat(String),
    AnnullaChat(String),
    CambiaTema,
    /// Passa dall'italiano all'inglese e viceversa.
    CambiaLingua,
    ChiudiProgetto,
    /// Salva in un solo file tutto ciò che è scritto a parole, senza codice.
    Esporta,
    /// Scrive nella pagina le risposte alle domande dell'agente e rifà il riepilogo.
    RispondiPagina(String),
    InterrompiBuild,
    /// Costruisce una pagina sola, lasciando le altre come sono.
    BuildPagina(String),
    /// Dice se una pagina è un documento (si legge, non diventa codice) oppure no.
    Documento { id: String, documento: bool },
    ApriFileBuild(String),
    ApriImpostazioni,
    SalvaImpostazioni,
    ChiudiImpostazioni,
    /// Init: salva il GDD e genera la Roadmap.
    InitGdd(String),
    /// Carica un file GDD dal disco nella casella di Init.
    ImportaFileGdd,
    /// Avvia la chat guidata per progettare il GDD insieme all'AI.
    ProgettaGddInChat,
    /// Rigenera/aggiorna la Roadmap dal GDD attuale.
    RigeneraRoadmap,
    /// Cambia lo stato di un traguardo nella Roadmap (es. Completato, Rimandato, DaFare).
    StatoTraguardo { id: String, stato: StatoTraguardo },
    /// Aggancia un traguardo della Roadmap alla Chat per lavorarci subito.
    LavoraSuTraguardo { id: String, titolo: String },
    /// Toglie il traguardo agganciato dalla Chat.
    SganciaTraguardo,
    /// Applica al codice SOLO il diff manuale delle pagine (Flusso 2).
    BuildDiff,
    /// Analizza il codice esistente (e l'eventuale GDD) ed estrae struttura, pagine umane e stato roadmap.
    AnalizzaCodice,
    /// Importa il modello 3D selezionato nella vista Asset 3D.
    ImportaModello3d,
    /// Elimina un modello 3D o un'animazione Kimodo dal progetto.
    EliminaAsset(String),
    /// Avvia o accoda NVIDIA Kimodo (AMD) per generare l'animazione configurata nella vista Asset 3D.
    GeneraKimodo,
    /// Accoda più animazioni insieme dal riquadro batch (`nome | durata | prompt`).
    AccodaBatchKimodo,
    /// Ferma la generazione Kimodo in corso e svuota la coda residua.
    InterrompiKimodo,
    /// Rimuove un elemento in attesa dalla coda Kimodo.
    RimuoviDaCodaKimodo(usize),
    /// Sceglie la cartella locale di NVIDIA Kimodo (kimodo.cpp o kimodo ROCm).
    ConfiguraCartellaKimodo,
    /// Precompila la chat con un prompt pronto per integrare nel codice l'asset 3D / animazione scelto.
    IntegraAssetInChat(String),
    /// Precompila la chat con tutti gli asset 3D e le animazioni selezionati tramite checkbox.
    IntegraAssetSelezionati,
    /// Apre la preview 3D interattiva di un'animazione BVH generata con Kimodo.
    AnteprimaAnimazione(String),
    /// Salva lo snapshot attuale senza toccare il codice (es. dopo correzioni di battitura).
    AllineaSnapshot,
}

/// Una scheda: fondo, bordo e angoli arrotondati.
pub fn scheda<R>(ui: &mut Ui, tema: &Tema, contenuto: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new()
        .fill(tema.scheda)
        .stroke(Stroke::new(1.0, tema.bordo))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            contenuto(ui)
        })
        .inner
}

/// Un riquadro colorato per avvisi, domande ed errori.
pub fn riquadro<R>(ui: &mut Ui, fondo: Color32, contenuto: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new()
        .fill(fondo)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            contenuto(ui)
        })
        .inner
}

pub fn pulsante_pieno(ui: &mut Ui, tema: &Tema, testo: &str, attivo: bool) -> Response {
    let pulsante = egui::Button::new(RichText::new(testo).color(tema.su_accento).strong())
        .fill(tema.accento)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(7));
    ui.add_enabled(attivo, pulsante)
}

pub fn pulsante(ui: &mut Ui, testo: &str, attivo: bool) -> Response {
    ui.add_enabled(attivo, egui::Button::new(testo).corner_radius(CornerRadius::same(7)))
}

/// Un pulsante senza fondo, per le azioni secondarie.
pub fn pulsante_nudo(ui: &mut Ui, tema: &Tema, testo: &str) -> Response {
    ui.add(egui::Button::new(RichText::new(testo).color(tema.tenue)).frame(false))
}

pub fn tenue(ui: &mut Ui, tema: &Tema, testo: impl Into<String>) -> Response {
    ui.label(RichText::new(testo).color(tema.tenue).size(12.5))
}

pub fn titolo_sezione(ui: &mut Ui, tema: &Tema, titolo: &str, nota: &str) {
    ui.label(RichText::new(titolo).strong().size(14.0));
    if !nota.is_empty() {
        tenue(ui, tema, nota);
    }
}

/// L'etichetta con lo stato di una pagina.
pub fn chip_stato(ui: &mut Ui, tema: &Tema, stato: Stato) {
    let colore = tema.colore_stato(stato);
    let nome = match stato {
        Stato::Scritta => t("Scritta"),
        Stato::Costruita => t("Costruita"),
        Stato::Provata => t("Provata"),
        Stato::DaRivedere => t("Da rivedere"),
        Stato::Documento => t("Documento"),
    };
    chip(ui, nome, colore);
}

pub fn chip(ui: &mut Ui, testo: &str, colore: Color32) {
    egui::Frame::new()
        .fill(tenue_di(colore, 0.2))
        .corner_radius(CornerRadius::same(9))
        .inner_margin(Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(testo).color(colore).size(11.5).strong());
        });
}

/// Un elenco puntato con il pallino dell'accento.
pub fn punti(ui: &mut Ui, tema: &Tema, righe: &[String]) {
    for riga in righe {
        ui.horizontal_top(|ui| {
            ui.label(RichText::new("•").color(tema.accento).strong());
            ui.add(egui::Label::new(riga.as_str()).wrap());
        });
    }
}
