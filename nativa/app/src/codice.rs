//! La sezione Build: il contenuto del codice del progetto in sola lettura.
//! L'alberatura dei file si trova nella barra laterale sinistra contestuale.

use eframe::egui::{self, RichText, Ui};
use pagine_motore::build::Origine;

use crate::lingua::{inglese, t};
use crate::pezzi::{chip, tenue, Azione};
use crate::stato::{Selezione, Sessione};
use crate::tema::Tema;

/// «file» in italiano non cambia al plurale; in inglese sì.
fn scegli_file(quanti: usize) -> &'static str {
    if inglese() && quanti != 1 {
        "files"
    } else {
        "file"
    }
}

pub fn vista(ui: &mut Ui, tema: &Tema, sessione: &mut Sessione, azioni: &mut Vec<Azione>) {
    let struttura = &sessione.quadro.struttura;

    ui.add_space(14.0);
    ui.horizontal(|ui| {
        ui.add_space(20.0);
        ui.vertical(|ui| {
            ui.label(RichText::new("Build").size(20.0).strong());
            let conta = |quale: fn(&Origine) -> bool| struttura.file.iter().filter(|f| quale(&f.origine)).count();
            let riassunto = if struttura.esiste {
                format!(
                    "{} {}: {} {}, {} {}, {} {}, {} {}.",
                    struttura.file.len(),
                    scegli_file(struttura.file.len()),
                    conta(|o| matches!(o, Origine::Pagina(_))),
                    t("di codice"),
                    conta(|o| matches!(o, Origine::Controllo(_))),
                    t("di controlli"),
                    conta(|o| matches!(o, Origine::Motore)),
                    t("del motore"),
                    conta(|o| matches!(o, Origine::Altro)),
                    t("altri"),
                )
            } else {
                t("Il codice prodotto dalle pagine. Qui è in sola lettura: per cambiarlo si cambia la pagina.").to_string()
            };
            tenue(ui, tema, riassunto);
            ui.add(
                egui::Label::new(
                    RichText::new(struttura.cartella.display().to_string())
                        .monospace()
                        .size(11.5)
                        .color(tema.tenue),
                )
                .truncate(),
            );
        });
    });
    ui.add_space(8.0);
    ui.separator();

    if !struttura.esiste || struttura.file.is_empty() {
        ui.add_space(30.0);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new(t("Non c'è ancora codice.")).size(16.0));
            tenue(ui, tema, t("Avvia una build: i file compariranno qui, ognuno con la pagina che lo ha prodotto."));
        });
        return;
    }

    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(tema.carta).inner_margin(egui::Margin::symmetric(20, 10)))
        .show(ui, |ui| {
            let Some((percorso, testo)) = &sessione.file_build else {
                ui.add_space(30.0);
                ui.vertical_centered(|ui| {
                    tenue(ui, tema, t("Scegli un file a sinistra per vederne il contenuto."));
                });
                return;
            };
            let origine = struttura.file.iter().find(|f| &f.percorso == percorso).map(|f| f.origine.clone());
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(percorso).monospace().strong());
                match &origine {
                    Some(Origine::Pagina(id)) => {
                        chip(ui, t("codice"), tema.accento);
                        tenue(ui, tema, t("scritto per la pagina"));
                        if ui.link(id).clicked() {
                            azioni.push(Azione::Scegli(Selezione::Pagina(id.clone())));
                        }
                    }
                    Some(Origine::Controllo(id)) => {
                        chip(ui, t("controlli"), tema.bene);
                        tenue(ui, tema, t("verificano la pagina"));
                        if ui.link(id).clicked() {
                            azioni.push(Azione::Scegli(Selezione::Pagina(id.clone())));
                        }
                    }
                    Some(Origine::Motore) => {
                        chip(ui, t("motore"), tema.tenue);
                        tenue(ui, tema, t("scritto dal motore delle pagine: collega i moduli e porta i cursori"));
                    }
                    _ => {
                        tenue(ui, tema, t("nessuna pagina lo ha prodotto"));
                    }
                }
            });
            ui.add_space(6.0);
            egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
                // Sola lettura: una stringa non modificabile fa da testo.
                let mut solo_lettura = testo.as_str();
                ui.add(
                    egui::TextEdit::multiline(&mut solo_lettura)
                        .code_editor()
                        .desired_width(f32::INFINITY)
                        .frame(egui::Frame::new()),
                );
            });
        });
}
