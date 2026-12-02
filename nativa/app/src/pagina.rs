//! La vista di una pagina: il testo, cosa ha capito l'agente, i cursori.

use eframe::egui::{self, FontId, Rect, RichText, Sense, Ui};
use pagine_motore::blocco::Stato;
use pagine_motore::progetto::Cursore;

use crate::icone::{self};
use crate::lingua::{inglese, motivo_stato, scegli, t, t_dinamico};
use crate::pezzi::{chip_stato, pulsante, pulsante_nudo, pulsante_pieno, punti, riquadro, scheda, tenue, titolo_sezione, Azione};
use crate::stato::{chiave_risposta_pagina, Lavoro, Selezione, Sessione};
use crate::tema::{colore_dominio, Tema};

const LARGHEZZA_MASSIMA: f32 = 760.0;

/// Un cursore con etichetta, valore e limiti. Restituisce il valore nuovo quando va salvato.
pub fn cursore(ui: &mut Ui, tema: &Tema, voce: &mut Cursore) -> Option<f64> {
    let mut da_salvare = None;
    ui.label(RichText::new(&voce.etichetta).strong().size(13.0));
    let mut valore = voce.valore;
    let ampiezza = (voce.max - voce.min).abs().max(f64::EPSILON);
    let passo = if ampiezza <= 2.0 { 0.01 } else if ampiezza <= 20.0 { 0.1 } else { 1.0 };
    ui.spacing_mut().slider_width = (ui.available_width() - 90.0).max(80.0);
    let risposta = ui.add(egui::Slider::new(&mut valore, voce.min..=voce.max).step_by(passo).fixed_decimals(if passo >= 1.0 { 0 } else if passo >= 0.1 { 1 } else { 2 }));
    if risposta.changed() {
        voce.valore = valore;
    }
    // Si salva quando si lascia il cursore, non a ogni movimento.
    if risposta.drag_stopped() || risposta.lost_focus() || (risposta.changed() && !risposta.dragged() && !risposta.has_focus()) {
        da_salvare = Some(voce.valore);
    }
    if !voce.da.is_empty() {
        ui.label(RichText::new(if inglese() { format!("from: “{}”", voce.da) } else { format!("da: «{}»", voce.da) }).color(tema.tenue).italics().size(11.5));
    }
    da_salvare
}

fn intestazione(ui: &mut Ui, tema: &Tema, sessione: &Sessione, id: &str, nuova: bool, relazione: bool, azioni: &mut Vec<Azione>) {
    let parti: Vec<&str> = id.split('/').collect();
    let stato = (!nuova && !relazione).then(|| sessione.quadro.stato(id));

    ui.horizontal(|ui| {
        let (zona, _) = ui.allocate_exact_size(egui::vec2(22.0, 22.0), Sense::hover());
        let icona = Rect::from_center_size(zona.center(), egui::vec2(20.0, 20.0));
        if relazione {
            icone::bollino(ui.painter(), icona, tema.relazione, "R", true, None, tema.carta);
        } else {
            let documento = stato == Some(Stato::Documento);
            let puntino = stato.filter(|s| *s != Stato::Documento).map(|s| tema.colore_stato(s));
            icone::bollino(ui.painter(), icona, colore_dominio(parti[0]), if documento { "D" } else { "P" }, documento, puntino, tema.carta);
        }
        for (i, parte) in parti.iter().enumerate() {
            if i > 0 {
                ui.label(RichText::new("/").color(tema.bordo).size(20.0));
            }
            let ultimo = i == parti.len() - 1;
            // La cartella fissa delle relazioni si mostra tradotta; l'indirizzo vero non cambia.
            let mostrata = if relazione && i == 0 { t_dinamico(parte) } else { parte.to_string() };
            let testo = RichText::new(mostrata).size(20.0);
            ui.label(if ultimo { testo.strong() } else { testo.color(tema.tenue) });
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if !nuova && pulsante_nudo(ui, tema, t("Elimina")).clicked() {
                azioni.push(Azione::ChiediElimina(id.to_string()));
            }
            if stato == Some(Stato::Costruita) && pulsante(ui, t("L'ho provata"), true).clicked() {
                azioni.push(Azione::Provata(id.to_string()));
            }
            let libero = sessione.in_corso.is_none();
            if let Some(stato) = stato {
                let documento = stato == Stato::Documento;
                let etichetta = if documento { t("Torna pagina di gioco") } else { t("È un documento") };
                let spiegazione = if documento {
                    t("Questa pagina tornerà a essere costruita come codice.")
                } else {
                    t("Un documento (visione, stile, appunti) si legge ma non diventa codice: la build lo salta.")
                };
                if ui.add_enabled(libero, egui::Button::new(etichetta)).on_hover_text(spiegazione).clicked() {
                    azioni.push(Azione::Documento { id: id.to_string(), documento: !documento });
                }
                if matches!(stato, Stato::Scritta | Stato::DaRivedere)
                    && pulsante(ui, t("Costruisci questa pagina"), libero)
                        .on_hover_text(t("Costruisce solo questa pagina, lasciando le altre come sono."))
                        .clicked()
                {
                    azioni.push(Azione::BuildPagina(id.to_string()));
                }
            }
        });
    });

    ui.horizontal_wrapped(|ui| {
        if nuova {
            tenue(ui, tema, t("Pagina nuova: scrivi e salva."));
        } else if relazione {
            let domini = sessione.quadro.progetto.relazioni.iter().find(|r| r.id == id).map(|r| r.domini.clone()).unwrap_or_default();
            let frase = match (domini.len() == 2, inglese()) {
                (true, true) => format!("Relation between {} and {}. The agents of both domains read it.", domini[0], domini[1]),
                (true, false) => format!("Relazione tra {} e {}. La leggono gli agenti dei due domini.", domini[0], domini[1]),
                (false, _) => t("Relazione. La leggono gli agenti dei due domini.").to_string(),
            };
            tenue(ui, tema, frase);
        } else if let Some(stato) = stato {
            chip_stato(ui, tema, stato);
            if let Some((_, motivo)) = sessione.quadro.stati.get(id) {
                if !motivo.is_empty() {
                    tenue(ui, tema, motivo_stato(motivo));
                }
            }
        }
    });
}

fn riepilogo(ui: &mut Ui, tema: &Tema, sessione: &mut Sessione, id: &str, azioni: &mut Vec<Azione>) {
    let da_salvare = sessione.editor.as_ref().map(|e| e.modificato()).unwrap_or(false);
    let in_attesa = sessione.in_corso == Some(Lavoro::Capisci(id.to_string()));
    let libero = sessione.in_corso.is_none();
    // Durante una build si può rispondere e confermare, tranne che sulla pagina in lavorazione:
    // la build riprende da sola la pagina sbloccata.
    let in_build = sessione.in_corso == Some(Lavoro::Build);
    let puo_sbloccare = libero || (in_build && sessione.pagina_in_costruzione() != Some(id));
    let vecchio = sessione.quadro.riepiloghi.contains_key(id) && sessione.quadro.riepilogo_attuale(id).is_none();

    scheda(ui, tema, |ui| {
        let Some(r) = sessione.quadro.riepilogo_attuale(id) else {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    let nota = if vecchio && in_build {
                        t("Il testo è cambiato: la build rifarà il riepilogo quando riprende questa pagina.")
                    } else if vecchio {
                        t("Il testo è cambiato: il riepilogo va rifatto.")
                    } else {
                        t("L'agente legge la pagina e dice a parole cosa costruirà.")
                    };
                    titolo_sezione(ui, tema, t("Ho capito che"), nota);
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if in_attesa {
                        ui.spinner();
                        tenue(ui, tema, t("Leggo la pagina…"));
                    } else if pulsante_pieno(ui, tema, t("Chiedi cosa ha capito"), libero).clicked() {
                        azioni.push(Azione::Capisci(id.to_string()));
                    }
                });
            });
            return;
        };

        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                let nota = if !r.domande.is_empty() {
                    t("Ci sono domande: rispondi qui sotto, e il riepilogo viene rifatto.")
                } else if r.confermato {
                    t("Confermato da te. Resta fisso finché non cambi il testo.")
                } else {
                    t("Leggi i punti: se vanno bene, conferma.")
                };
                titolo_sezione(ui, tema, t("Ho capito che"), nota);
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if r.confermato {
                    ui.label(RichText::new(t("Confermato")).color(tema.bene).strong());
                } else if pulsante_pieno(ui, tema, t("Conferma"), r.domande.is_empty() && puo_sbloccare).clicked() {
                    azioni.push(Azione::Conferma(id.to_string()));
                }
                if in_attesa {
                    ui.spinner();
                } else if ui.add_enabled(libero, egui::Button::new(RichText::new(t("Rifai")).color(tema.tenue)).frame(false)).clicked() {
                    azioni.push(Azione::Capisci(id.to_string()));
                }
            });
        });
        ui.add_space(6.0);

        if !r.domande.is_empty() {
            riquadro(ui, tema.fondo_avviso, |ui| {
                ui.label(RichText::new(t("Domande")).color(tema.avviso).strong());
                let mut scritta = false;
                let mut invio = false;
                for (i, domanda) in r.domande.iter().enumerate() {
                    ui.add_space(2.0);
                    ui.add(egui::Label::new(RichText::new(domanda).color(tema.avviso)).wrap());
                    // Ogni domanda ha la sua casella: la risposta resta legata a quella domanda.
                    let testo = sessione.risposte.entry(chiave_risposta_pagina(id, i)).or_default();
                    let campo = ui.add(egui::TextEdit::singleline(testo).hint_text(t("La tua risposta…")).desired_width(f32::INFINITY));
                    scritta |= !testo.trim().is_empty();
                    invio |= campo.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let pronto = scritta && puo_sbloccare && !da_salvare;
                    if (pulsante_pieno(ui, tema, t("Invia le risposte"), pronto).clicked() || invio) && pronto {
                        azioni.push(Azione::RispondiPagina(id.to_string()));
                    }
                    if da_salvare {
                        ui.label(RichText::new(t("Prima salva le modifiche al testo.")).color(tema.avviso).size(12.0));
                    } else if in_build {
                        ui.label(RichText::new(t("La build riprende questa pagina da sola, dopo le altre.")).color(tema.avviso).size(12.0));
                    } else {
                        ui.label(RichText::new(t("Finiscono nella pagina, sotto «Chiarimenti».")).color(tema.avviso).size(12.0));
                    }
                });
            });
            ui.add_space(6.0);
        }
        punti(ui, tema, &r.punti);

        if !r.parti.aspetto.is_empty() || !r.parti.carattere.is_empty() {
            ui.add_space(4.0);
            ui.separator();
            for (nome, testo) in [(t("Aspetto."), &r.parti.aspetto), (t("Carattere."), &r.parti.carattere)] {
                if !testo.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(nome).strong());
                        ui.label(RichText::new(testo).color(tema.tenue));
                    });
                }
            }
        }
    });
}

pub fn pagina(ui: &mut Ui, tema: &Tema, sessione: &mut Sessione, azioni: &mut Vec<Azione>) {
    let Some(id) = sessione.editor.as_ref().map(|e| e.id.clone()) else { return };
    let nuova = matches!(sessione.selezione, Selezione::Nuova(_));
    let relazione = id.starts_with("relazioni/");

    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        // Il contenuto sta in una colonna centrata, comoda da leggere.
        let larghezza = (ui.available_width() - 48.0).min(LARGHEZZA_MASSIMA);
        let margine = ((ui.available_width() - larghezza) / 2.0).max(0.0);
        ui.horizontal_top(|ui| {
            ui.add_space(margine);
            ui.vertical(|ui| {
                ui.set_width(larghezza);
                ui.add_space(18.0);
                intestazione(ui, tema, sessione, &id, nuova, relazione, azioni);
                ui.add_space(8.0);

                // Il testo della pagina.
                scheda(ui, tema, |ui| {
                    let Some(editor) = sessione.editor.as_mut() else { return };
                    ui.add(
                        egui::TextEdit::multiline(&mut editor.testo)
                            .hint_text(t("Descrivi a parole cosa deve fare, come lo diresti in chat."))
                            .font(FontId::proportional(16.0))
                            .desired_width(f32::INFINITY)
                            .desired_rows(8)
                            .frame(egui::Frame::new()),
                    );
                    ui.separator();
                    let modificato = editor.modificato();
                    let vuoto = editor.testo.trim().is_empty();
                    ui.horizontal(|ui| {
                        let nota = if modificato {
                            t("Modifiche non salvate. Ctrl+S per salvare.")
                        } else if nuova {
                            t("Scrivi il testo della pagina.")
                        } else {
                            t("Salvata.")
                        };
                        tenue(ui, tema, nota);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if pulsante_pieno(ui, tema, t("Salva"), modificato && !vuoto).clicked() {
                                azioni.push(Azione::Salva);
                            }
                            // Qui «Annulla» rimette il testo salvato: in inglese è «Revert».
                            if modificato && !nuova && pulsante_nudo(ui, tema, scegli("Annulla", "Revert")).clicked() {
                                editor.testo = editor.originale.clone();
                            }
                        });
                    });
                    if modificato && !vuoto && ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::S)) {
                        azioni.push(Azione::Salva);
                    }
                });

                let documento = sessione.quadro.stato(&id) == Stato::Documento;
                if !nuova && !relazione && documento {
                    ui.add_space(10.0);
                    scheda(ui, tema, |ui| {
                        titolo_sezione(ui, tema, t("Documento"), t("Questa pagina si legge, ma non diventa codice: la build la salta."));
                        tenue(ui, tema, t("Usala per visione, stile, appunti e tutto ciò che descrive il progetto senza essere una parte da costruire."));
                    });
                } else if !nuova && !relazione {
                    resto_della_pagina(ui, tema, sessione, &id, azioni);
                }
                ui.add_space(24.0);
            });
        });
    });
}

fn resto_della_pagina(ui: &mut Ui, tema: &Tema, sessione: &mut Sessione, id: &str, azioni: &mut Vec<Azione>) {
    // L'ultima build non riuscita, se c'è.
    if let Some(dettaglio) = sessione.quadro.blocco.pagine.get(id).and_then(|v| v.dettaglio.clone()).filter(|d| !d.is_empty()) {
        ui.add_space(10.0);
        riquadro(ui, tema.fondo_avviso, |ui| {
            egui::CollapsingHeader::new(RichText::new(t("L'ultima build di questa pagina non è riuscita")).color(tema.avviso).strong())
                .id_salt(("errore", id))
                .show(ui, |ui| {
                    ui.add(egui::Label::new(RichText::new(dettaglio).monospace().size(11.5).color(tema.avviso)).wrap());
                });
        });
    }

    ui.add_space(10.0);
    riepilogo(ui, tema, sessione, id, azioni);

    // I cursori della pagina.
    ui.add_space(10.0);
    let chiave = sessione.quadro.riepiloghi.get(id).map(|r| r.chiave.clone()).filter(|c| !c.is_empty()).unwrap_or_else(|| id.to_string());
    scheda(ui, tema, |ui| {
        titolo_sezione(ui, tema, t("Cursori"), t("I numeri di questa pagina. Cambiarli non ricostruisce nulla."));
        ui.add_space(4.0);
        match sessione.quadro.valori.get_mut(&chiave) {
            Some(cursori) if !cursori.is_empty() => {
                let quanti = cursori.len();
                for (i, (nome, voce)) in cursori.iter_mut().enumerate() {
                    ui.push_id(nome, |ui| {
                        if let Some(valore) = cursore(ui, tema, voce) {
                            azioni.push(Azione::Valore { pagina: chiave.clone(), chiave: nome.clone(), valore });
                        }
                    });
                    if i + 1 < quanti {
                        ui.separator();
                    }
                }
            }
            _ => {
                tenue(ui, tema, t("Nessun cursore. Nascono da soli quando l'agente legge la pagina."));
            }
        }
    });

    // Relazioni del dominio e codice prodotto.
    let relazioni = sessione.quadro.progetto.pagine.iter().find(|p| p.id == id).map(|p| p.relazioni.clone()).unwrap_or_default();
    let file = sessione.quadro.blocco.pagine.get(id).map(|v| v.file.clone()).unwrap_or_default();
    if !relazioni.is_empty() {
        ui.add_space(10.0);
        scheda(ui, tema, |ui| {
            titolo_sezione(ui, tema, t("Relazioni"), t("Le pagine che collegano questo dominio agli altri."));
            for r in &relazioni {
                let nome = r.strip_prefix("relazioni/").unwrap_or(r);
                if ui.link(nome).clicked() {
                    azioni.push(Azione::Scegli(Selezione::Pagina(r.clone())));
                }
            }
        });
    }
    if !file.is_empty() {
        ui.add_space(10.0);
        scheda(ui, tema, |ui| {
            titolo_sezione(ui, tema, t("Codice prodotto"), t("Scritto dagli agenti. Non serve aprirlo."));
            for f in &file {
                ui.label(RichText::new(f).monospace().size(12.0).color(tema.tenue));
            }
        });
    }
}
