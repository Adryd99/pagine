//! La sezione Build: la struttura del codice prodotto.
//! A sinistra i file, ognuno con la pagina che lo ha generato; a destra il contenuto, in sola lettura.

use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Rect, RichText, Sense, Ui};
use pagine_motore::build::{FileBuild, Origine};

use crate::icone::{self, LATO};
use crate::lingua::{inglese, t};
use crate::pezzi::{chip, tenue, Azione};
use crate::stato::{Selezione, Sessione};
use crate::tema::{colore_dominio, Tema};

const ALTEZZA_RIGA: f32 = 24.0;
const RIENTRO: f32 = 14.0;

/// La lettera e il colore del bollino di un file, secondo da dove viene.
fn aspetto(tema: &Tema, origine: &Origine) -> (&'static str, Color32, String) {
    match origine {
        Origine::Pagina(id) => ("C", colore_dominio(id.split('/').next().unwrap_or("")), id.clone()),
        Origine::Controllo(id) => ("T", tema.bene, if inglese() { format!("checks for {id}") } else { format!("controlli di {id}") }),
        Origine::Motore => ("M", tema.tenue, t("motore delle pagine").to_string()),
        Origine::Altro => ("·", tema.tenue, String::new()),
    }
}

/// «file» in italiano non cambia al plurale; in inglese sì.
fn scegli_file(quanti: usize) -> &'static str {
    if inglese() && quanti != 1 {
        "files"
    } else {
        "file"
    }
}

fn dimensione(byte: u64) -> String {
    if byte < 1024 {
        format!("{byte} B")
    } else if byte < 1024 * 1024 {
        format!("{:.1} kB", byte as f64 / 1024.0)
    } else {
        format!("{:.1} MB", byte as f64 / (1024.0 * 1024.0))
    }
}

/// Una riga dell'elenco: una cartella, oppure un file con il suo bollino.
fn riga(ui: &mut Ui, tema: &Tema, livello: usize, attiva: bool, disegna: impl FnOnce(&egui::Painter, Rect, f32, Color32)) -> egui::Response {
    let (rect, risposta) = ui.allocate_exact_size(egui::vec2(ui.available_width(), ALTEZZA_RIGA), Sense::click());
    let p = ui.painter().with_clip_rect(rect);
    let fondo = if attiva {
        p.rect_filled(rect, CornerRadius::ZERO, tema.selezione);
        tema.selezione
    } else if risposta.hovered() {
        p.rect_filled(rect, CornerRadius::ZERO, tema.velo);
        tema.carta
    } else {
        tema.carta
    };
    disegna(&p, rect, rect.left() + 10.0 + livello as f32 * RIENTRO, fondo);
    risposta
}

fn elenco(ui: &mut Ui, tema: &Tema, file: &[FileBuild], aperto: Option<&str>, azioni: &mut Vec<Azione>) {
    ui.spacing_mut().item_spacing.y = 0.0;
    let mut cartelle_mostrate: Vec<String> = Vec::new();
    for f in file {
        let parti: Vec<&str> = f.percorso.split('/').collect();
        let (cartelle, nome) = parti.split_at(parti.len() - 1);

        // Le cartelle si scrivono una volta sola, quando si entra.
        let comuni = cartelle_mostrate.iter().zip(cartelle.iter()).take_while(|(a, b)| a.as_str() == **b).count();
        cartelle_mostrate.truncate(comuni);
        for (livello, cartella) in cartelle.iter().enumerate().skip(comuni) {
            riga(ui, tema, livello, false, |p, rect, x, _| {
                let zona = Rect::from_center_size(egui::pos2(x + LATO / 2.0, rect.center().y), egui::vec2(LATO, LATO));
                icone::cartella(p, zona, tema.tenue, true);
                p.text(egui::pos2(x + LATO + 6.0, rect.center().y), Align2::LEFT_CENTER, cartella, FontId::proportional(13.0), tema.inchiostro);
            });
            cartelle_mostrate.push(cartella.to_string());
        }

        let (lettera, colore, da) = aspetto(tema, &f.origine);
        let attiva = aperto == Some(f.percorso.as_str());
        let risposta = riga(ui, tema, cartelle.len(), attiva, |p, rect, x, fondo| {
            let zona = Rect::from_center_size(egui::pos2(x + LATO / 2.0, rect.center().y), egui::vec2(LATO, LATO));
            icone::bollino(p, zona, colore, lettera, true, None, fondo);
            let peso = p.text(
                egui::pos2(rect.right() - 8.0, rect.center().y),
                Align2::RIGHT_CENTER,
                dimensione(f.dimensione),
                FontId::proportional(11.0),
                tema.tenue,
            );
            let zona_nome = Rect::from_min_max(rect.min, egui::pos2(peso.left() - 6.0, rect.bottom()));
            p.with_clip_rect(zona_nome).text(
                egui::pos2(x + LATO + 6.0, rect.center().y),
                Align2::LEFT_CENTER,
                nome[0],
                FontId::proportional(13.0),
                tema.inchiostro,
            );
        });
        let risposta = if da.is_empty() { risposta } else { risposta.on_hover_text(da) };
        if risposta.clicked() {
            azioni.push(Azione::ApriFileBuild(f.percorso.clone()));
        }
    }
}

pub fn vista(ui: &mut Ui, tema: &Tema, sessione: &mut Sessione, azioni: &mut Vec<Azione>) {
    let struttura = &sessione.quadro.struttura;

    ui.add_space(18.0);
    ui.horizontal(|ui| {
        ui.add_space(28.0);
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
            ui.add(egui::Label::new(RichText::new(struttura.cartella.display().to_string()).monospace().size(11.5).color(tema.tenue)).truncate());
        });
    });
    ui.add_space(10.0);

    if !struttura.esiste || struttura.file.is_empty() {
        ui.add_space(30.0);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new(t("Non c'è ancora codice.")).size(16.0));
            tenue(ui, tema, t("Avvia una build: i file compariranno qui, ognuno con la pagina che lo ha prodotto."));
        });
        return;
    }

    let aperto = sessione.file_build.as_ref().map(|(percorso, _)| percorso.clone());

    egui::Panel::left("file-della-build")
        .default_size(340.0)
        .size_range(220.0..=560.0)
        .frame(egui::Frame::new().fill(tema.carta))
        .show(ui, |ui| {
            // La legenda dei bollini.
            ui.horizontal_wrapped(|ui| {
                ui.add_space(10.0);
                ui.spacing_mut().item_spacing.x = 4.0;
                for (lettera, nome, colore) in
                    [("C", t("codice di una pagina"), tema.accento), ("T", t("controlli"), tema.bene), ("M", t("motore"), tema.tenue)]
                {
                    let (zona, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), Sense::hover());
                    icone::bollino(ui.painter(), zona, colore, lettera, true, None, tema.carta);
                    ui.label(RichText::new(nome).color(tema.tenue).size(11.0));
                    ui.add_space(6.0);
                }
            });
            ui.add_space(4.0);
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                elenco(ui, tema, &struttura.file, aperto.as_deref(), azioni);
            });
        });

    egui::CentralPanel::default().frame(egui::Frame::new().fill(tema.carta).inner_margin(egui::Margin::symmetric(16, 0))).show(ui, |ui| {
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
            ui.add(egui::TextEdit::multiline(&mut solo_lettura).code_editor().desired_width(f32::INFINITY).frame(egui::Frame::new()));
        });
    });
}
