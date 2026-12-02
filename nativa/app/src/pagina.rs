//! La vista di una pagina descrittiva (Specchio Vivente):
//! testo umano modificabile, diff rispetto al codice attuale e cursori regolabili.

use eframe::egui::{self, FontId, Rect, RichText, Sense, Ui};
use pagine_motore::progetto::Cursore;
use pagine_motore::snapshot::AzioneDiff;

use crate::icone;
use crate::lingua::{inglese, t, t_dinamico};
use crate::pezzi::{chip, pulsante, pulsante_nudo, pulsante_pieno, riquadro, scheda, tenue, titolo_sezione, Azione};
use crate::stato::{Selezione, Sessione};
use crate::tema::{colore_dominio, Tema};

const LARGHEZZA_MASSIMA: f32 = 780.0;

/// Un cursore con etichetta, valore e limiti. Restituisce il valore nuovo quando va salvato.
pub fn cursore(ui: &mut Ui, tema: &Tema, voce: &mut Cursore) -> Option<f64> {
    let mut da_salvare = None;
    ui.label(RichText::new(&voce.etichetta).strong().size(13.0));
    let mut valore = voce.valore;
    let ampiezza = (voce.max - voce.min).abs().max(f64::EPSILON);
    let passo = if ampiezza <= 2.0 { 0.01 } else if ampiezza <= 20.0 { 0.1 } else { 1.0 };
    ui.spacing_mut().slider_width = (ui.available_width() - 90.0).max(80.0);
    let risposta = ui.add(
        egui::Slider::new(&mut valore, voce.min..=voce.max)
            .step_by(passo)
            .fixed_decimals(if passo >= 1.0 { 0 } else if passo >= 0.1 { 1 } else { 2 }),
    );
    if risposta.changed() {
        voce.valore = valore;
    }
    if risposta.drag_stopped() || risposta.lost_focus() || (risposta.changed() && !risposta.dragged() && !risposta.has_focus()) {
        da_salvare = Some(voce.valore);
    }
    if !voce.da.is_empty() {
        ui.label(
            RichText::new(if inglese() { format!("from: “{}”", voce.da) } else { format!("da: «{}»", voce.da) })
                .color(tema.tenue)
                .italics()
                .size(11.5),
        );
    }
    da_salvare
}

fn intestazione(ui: &mut Ui, tema: &Tema, sessione: &Sessione, id: &str, nuova: bool, relazione: bool, azioni: &mut Vec<Azione>) {
    let parti: Vec<&str> = id.split('/').collect();
    let pagina = sessione.quadro.progetto.pagine.iter().find(|p| p.id == id);
    let documento = pagina.map(|p| p.documento).unwrap_or(false);
    let voce_diff = sessione.quadro.diff.voce(id);

    ui.horizontal(|ui| {
        let (zona, _) = ui.allocate_exact_size(egui::vec2(22.0, 22.0), Sense::hover());
        let icona = Rect::from_center_size(zona.center(), egui::vec2(20.0, 20.0));
        if relazione {
            icone::bollino(ui.painter(), icona, tema.relazione, "R", true, None, tema.carta);
        } else {
            let puntino = if documento {
                None
            } else if voce_diff.is_some() {
                Some(tema.avviso)
            } else {
                Some(tema.bene)
            };
            icone::bollino(ui.painter(), icona, colore_dominio(parti[0]), if documento { "D" } else { "P" }, documento, puntino, tema.carta);
        }
        for (i, parte) in parti.iter().enumerate() {
            if i > 0 {
                ui.label(RichText::new("/").color(tema.bordo).size(20.0));
            }
            let ultimo = i == parti.len() - 1;
            let mostrata = if relazione && i == 0 { t_dinamico(parte) } else { parte.to_string() };
            let testo = RichText::new(mostrata).size(20.0);
            ui.label(if ultimo { testo.strong() } else { testo.color(tema.tenue) });
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let libero = sessione.in_corso.is_none();
            if !nuova && pulsante_nudo(ui, tema, t("Elimina")).clicked() {
                azioni.push(Azione::ChiediElimina(id.to_string()));
            }
            if !nuova && !relazione {
                let etichetta = if documento { t("Torna pagina di gioco") } else { t("È un documento") };
                if pulsante(ui, etichetta, libero).clicked() {
                    azioni.push(Azione::Documento { id: id.to_string(), documento: !documento });
                }
            }
        });
    });

    ui.horizontal_wrapped(|ui| {
        if nuova {
            chip(ui, t("nuova"), tema.accento);
            tenue(ui, tema, t("Scrivi e salva: poi premi Applica in alto per implementarla nel codice."));
        } else if documento {
            chip(ui, t("Documento"), tema.tenue);
            tenue(ui, tema, t("Documento di riferimento (es. GDD, stile, note): guida l'AI ma non diventa codice da solo."));
        } else if let Some(d) = voce_diff {
            let (etichetta, col) = match d.azione {
                AzioneDiff::Aggiunta => (t("Nuova (da applicare)"), tema.accento),
                AzioneDiff::Modificata => (t("Modificata a mano"), tema.avviso),
                AzioneDiff::Rimossa => (t("Rimossa"), tema.errore),
            };
            chip(ui, etichetta, col);
            tenue(ui, tema, t("Premi «Applica» nella barra in alto per aggiornare solo il codice impattato."));
        } else {
            chip(ui, t("Sincronizzata"), tema.bene);
            tenue(ui, tema, t("Allineata al codice attuale. Puoi modificare, aggiungere o togliere dettagli liberamente."));
        }
    });
}

fn sezione_valori(ui: &mut Ui, tema: &Tema, sessione: &mut Sessione, id: &str, azioni: &mut Vec<Azione>) {
    let chiave = sessione
        .quadro
        .riepiloghi
        .get(id)
        .map(|r| r.chiave.clone())
        .filter(|c| !c.is_empty())
        .unwrap_or_else(|| id.to_string());
    let Some(cursori) = sessione.quadro.valori.get_mut(&chiave) else { return };
    if cursori.is_empty() {
        return;
    }

    ui.add_space(12.0);
    scheda(ui, tema, |ui| {
        titolo_sezione(
            ui,
            tema,
            t("Valori regolabili"),
            t("Sposta un cursore per tarare il gioco subito, senza rigenerare il codice."),
        );
        ui.add_space(6.0);
        for (nome, voce) in cursori.iter_mut() {
            if let Some(nuovo) = cursore(ui, tema, voce) {
                azioni.push(Azione::Valore {
                    pagina: chiave.clone(),
                    chiave: nome.clone(),
                    valore: nuovo,
                });
            }
            ui.add_space(4.0);
        }
    });
}

pub fn pagina(ui: &mut Ui, tema: &Tema, sessione: &mut Sessione, azioni: &mut Vec<Azione>) {
    let (id, nuova) = match &sessione.selezione {
        Selezione::Pagina(id) => (id.clone(), false),
        Selezione::Nuova(id) => (id.clone(), true),
        _ => return,
    };
    let relazione = id.starts_with("relazioni/");

    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        egui::Frame::new().inner_margin(egui::Margin::symmetric(24, 18)).show(ui, |ui| {
            let larghezza = ui.available_width().min(LARGHEZZA_MASSIMA);
            ui.set_max_width(larghezza);

            intestazione(ui, tema, sessione, &id, nuova, relazione, azioni);
            ui.add_space(14.0);

            // Editor del testo umano
            scheda(ui, tema, |ui| {
                let Some(editor) = &mut sessione.editor else { return };
                let modificato = editor.modificato();
                let pronto = modificato && !editor.testo.trim().is_empty();

                ui.horizontal(|ui| {
                    titolo_sezione(
                        ui,
                        tema,
                        t("Descrizione in linguaggio umano"),
                        t("Scrivi cosa fa questo argomento del gioco, senza dettagli tecnici di codice."),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if pulsante_pieno(ui, tema, t("Salva"), pronto).clicked() {
                            azioni.push(Azione::Salva);
                        }
                        if modificato && !nuova && pulsante_nudo(ui, tema, t("Ripristina")).clicked() {
                            editor.testo = editor.originale.clone();
                        }
                    });
                });
                ui.add_space(8.0);
                let resp = ui.add(
                    egui::TextEdit::multiline(&mut editor.testo)
                        .desired_width(f32::INFINITY)
                        .desired_rows(12)
                        .font(FontId::proportional(14.0))
                        .hint_text(t("Descrivi comportamenti, regole e interazioni di questa sezione del gioco…")),
                );
                // Ctrl+S per salvare rapidamente.
                if resp.has_focus() && pronto && ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::S)) {
                    azioni.push(Azione::Salva);
                }
            });

            // Diff live rispetto allo snapshot sincronizzato col codice
            if let Some(voce_diff) = sessione.quadro.diff.voce(&id).cloned() {
                if !voce_diff.righe.is_empty() {
                    ui.add_space(12.0);
                    riquadro(ui, tema.incavo, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(t("Differenze rispetto al codice attuale")).strong().size(13.0));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if pulsante(ui, t("Applica ora"), sessione.in_corso.is_none()).clicked() {
                                    azioni.push(Azione::BuildDiff);
                                }
                            });
                        });
                        ui.add_space(4.0);
                        for riga in voce_diff.righe.lines() {
                            let c = if riga.starts_with('+') {
                                tema.bene
                            } else if riga.starts_with('−') {
                                tema.errore
                            } else {
                                tema.tenue
                            };
                            ui.add(egui::Label::new(RichText::new(riga).color(c).size(12.5)).wrap());
                        }
                    });
                }
            }

            if !nuova && !relazione {
                sezione_valori(ui, tema, sessione, &id, azioni);
            }
        });
    });
}
