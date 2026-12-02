//! La sezione Init (GDD) e Roadmap & Avanzamento.
//!
//! Se il progetto non ha ancora una roadmap, offre due strade rapide:
//! 1. Importare o scrivere un Document Design (GDD) e generare le Milestone;
//! 2. Progettare il GDD insieme all'AI direttamente in Chat.
//!
//! Quando la roadmap esiste, mostra l'avanzamento reale per Milestone e Traguardo,
//! collegato alle pagine umane e agganciabile con 1 click alla Chat.

use eframe::egui::{self, CornerRadius, FontId, Margin, RichText, Stroke, Ui};
use pagine_motore::roadmap::{StatoTraguardo, PAGINA_GDD};

use crate::lingua::{inglese, t};
use crate::pezzi::{chip, pulsante, pulsante_nudo, pulsante_pieno, riquadro, scheda, tenue, titolo_sezione, Azione};
use crate::stato::{Lavoro, Selezione, Sessione};
use crate::tema::Tema;

const LARGHEZZA_MASSIMA: f32 = 860.0;

fn colore_stato_traguardo(tema: &Tema, stato: StatoTraguardo) -> egui::Color32 {
    match stato {
        StatoTraguardo::DaFare => tema.tenue,
        StatoTraguardo::InCorso => tema.accento,
        StatoTraguardo::Completato => tema.bene,
        StatoTraguardo::DaRiallineare => tema.avviso,
        StatoTraguardo::Rimandato => tema.tenue,
    }
}

fn etichetta_stato_traguardo(stato: StatoTraguardo) -> &'static str {
    match stato {
        StatoTraguardo::DaFare => t("da fare"),
        StatoTraguardo::InCorso => t("in corso"),
        StatoTraguardo::Completato => t("completato"),
        StatoTraguardo::DaRiallineare => t("da riallineare"),
        StatoTraguardo::Rimandato => t("rimandato"),
    }
}

fn schermata_init(ui: &mut Ui, tema: &Tema, sessione: &mut Sessione, azioni: &mut Vec<Azione>) {
    let libero = sessione.in_corso.is_none();
    let in_init = matches!(
        sessione.in_corso,
        Some(Lavoro::InitGdd(_)) | Some(Lavoro::RigeneraRoadmap) | Some(Lavoro::AnalizzaCodice)
    );
    let ha_codice = sessione.quadro.struttura.esiste && !sessione.quadro.struttura.file.is_empty();

    ui.label(RichText::new(t("Init · Document Design & Roadmap")).size(22.0).strong());
    tenue(
        ui,
        tema,
        t("Importa o scrivi il Document Design (GDD) del tuo gioco, oppure progettalo insieme all'AI in chat. Da lì il motore costruisce la Roadmap con milestone e avanzamento."),
    );
    ui.add_space(12.0);

    // Azioni rapide
    scheda(ui, tema, |ui| {
        titolo_sezione(
            ui,
            tema,
            t("1. Document Design (GDD)"),
            t("Incolla il testo, carica un file .md/.txt oppure fatti guidare dalla chat a destra."),
        );
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            if pulsante(ui, t("Importa file GDD (.md / .txt)…"), libero).clicked() {
                azioni.push(Azione::ImportaFileGdd);
            }
            if pulsante(ui, t("Progetta il GDD in Chat →"), libero).clicked() {
                azioni.push(Azione::ProgettaGddInChat);
            }
        });
        ui.add_space(8.0);

        ui.add(
            egui::TextEdit::multiline(&mut sessione.bozza_gdd)
                .desired_width(f32::INFINITY)
                .desired_rows(12)
                .font(FontId::proportional(13.5))
                .hint_text(t("# Titolo del gioco\n\n## Core Loop\n- Movimento in terza persona e schivata\n- Combattimento con combo e abilità\n\n## Nemici & Boss\n- Nemici base con pattugliamento\n- Primo boss con due fasi"))
                .interactive(libero),
        );
        ui.add_space(10.0);

        ui.horizontal_wrapped(|ui| {
            let pronto = libero && !sessione.bozza_gdd.trim().is_empty();
            if ha_codice {
                if pulsante_pieno(ui, tema, t("Estrai pagine e roadmap dal codice →"), libero).clicked() {
                    azioni.push(Azione::AnalizzaCodice);
                }
                if pulsante(ui, t("Salva GDD e genera Roadmap"), pronto).clicked() {
                    azioni.push(Azione::InitGdd(sessione.bozza_gdd.clone()));
                }
            } else if pulsante_pieno(ui, tema, t("Salva GDD e genera Roadmap"), pronto).clicked() {
                azioni.push(Azione::InitGdd(sessione.bozza_gdd.clone()));
            }
            if in_init {
                ui.spinner();
                tenue(ui, tema, &sessione.stato_lavoro);
            }
        });
    });

    ui.add_space(10.0);
    riquadro(ui, tema.incavo, |ui| {
        tenue(
            ui,
            tema,
            t("Puoi anche iniziare subito scrivendo normalmente nella Chat a destra: ogni modifica al codice aggiornerà automaticamente le Pagine descrittive in linguaggio umano."),
        );
    });
}

pub fn vista(ui: &mut Ui, tema: &Tema, sessione: &mut Sessione, azioni: &mut Vec<Azione>) {
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        egui::Frame::new().inner_margin(Margin::symmetric(24, 18)).show(ui, |ui| {
            let larghezza = ui.available_width().min(LARGHEZZA_MASSIMA);
            ui.set_max_width(larghezza);

            let Some(roadmap) = sessione.quadro.roadmap.clone() else {
                schermata_init(ui, tema, sessione, azioni);
                return;
            };

            let libero = sessione.in_corso.is_none();
            let (fatti, totali) = roadmap.avanzamento();
            let pct = (roadmap.frazione() * 100.0).round() as u32;

            // Intestazione e riepilogo avanzamento globale
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new(t("Roadmap & Avanzamento")).size(22.0).strong());
                    tenue(
                        ui,
                        tema,
                        if inglese() {
                            format!("{fatti} of {totali} active goals completed ({pct}%)")
                        } else {
                            format!("{fatti} di {totali} traguardi attivi completati ({pct}%)")
                        },
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if sessione.quadro.struttura.esiste
                        && !sessione.quadro.struttura.file.is_empty()
                        && pulsante(ui, t("Estrai dal codice"), libero)
                            .on_hover_text(t("Rilegge il codice sorgente esistente ed estrae struttura, pagine umane e avanzamento reale."))
                            .clicked()
                    {
                        azioni.push(Azione::AnalizzaCodice);
                    }
                    if pulsante(ui, t("Aggiorna dal GDD"), libero)
                        .on_hover_text(t("Rilegge il GDD e aggiorna la roadmap conservando i traguardi già completati."))
                        .clicked()
                    {
                        azioni.push(Azione::RigeneraRoadmap);
                    }
                    if sessione.quadro.esiste(PAGINA_GDD)
                        && pulsante(ui, t("Apri GDD"), true).clicked()
                    {
                        azioni.push(Azione::Scegli(Selezione::Pagina(PAGINA_GDD.to_string())));
                    }
                });
            });

            ui.add_space(10.0);

            // Scheda barra globale + pulsante Prossimo Passo
            scheda(ui, tema, |ui| {
                ui.add(
                    egui::ProgressBar::new(roadmap.frazione())
                        .desired_width(ui.available_width())
                        .desired_height(12.0)
                        .fill(tema.bene),
                );
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    if let Some(prossimo) = roadmap.prossimo() {
                        if pulsante_pieno(ui, tema, t("Lavora sul prossimo passo →"), libero).clicked() {
                            azioni.push(Azione::LavoraSuTraguardo {
                                id: prossimo.id.clone(),
                                titolo: prossimo.titolo.clone(),
                            });
                        }
                        tenue(
                            ui,
                            tema,
                            if inglese() {
                                format!("Next: {}", prossimo.titolo)
                            } else {
                                format!("Prossimo: {}", prossimo.titolo)
                            },
                        );
                    } else if totali > 0 {
                        chip(ui, t("Tutti i traguardi completati!"), tema.bene);
                    }
                });
            });

            ui.add_space(14.0);

            // Elenco Milestone
            for ms in &roadmap.milestone {
                let (m_fatti, m_tot) = ms.avanzamento();
                scheda(ui, tema, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&ms.titolo).strong().size(15.0));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let colore = if m_tot > 0 && m_fatti == m_tot { tema.bene } else { tema.tenue };
                            chip(ui, &format!("{m_fatti}/{m_tot}"), colore);
                        });
                    });
                    if !ms.descrizione.is_empty() {
                        tenue(ui, tema, &ms.descrizione);
                    }
                    ui.add_space(6.0);

                    for tr in &ms.traguardi {
                        let agganciato = sessione.traguardo_attivo.as_ref().map(|(id, _)| id == &tr.id).unwrap_or(false);
                        let rimandato = tr.stato == StatoTraguardo::Rimandato;
                        let bordo = if agganciato { tema.accento } else { tema.bordo };

                        egui::Frame::new()
                            .fill(tema.incavo)
                            .stroke(Stroke::new(1.0, bordo))
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(Margin::symmetric(10, 8))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                if rimandato {
                                    ui.multiply_opacity(0.6);
                                }
                                ui.horizontal_wrapped(|ui| {
                                    chip(ui, etichetta_stato_traguardo(tr.stato), colore_stato_traguardo(tema, tr.stato));
                                    let titolo = RichText::new(&tr.titolo).strong().size(13.0);
                                    ui.label(if rimandato { titolo.strikethrough() } else { titolo });
                                    if tr.extra {
                                        chip(ui, t("extra"), tema.relazione);
                                    }

                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        // Rimanda / Riprendi
                                        let (etichetta_rim, prossimo_stato) = if rimandato {
                                            (t("Riprendi"), StatoTraguardo::DaFare)
                                        } else {
                                            (t("Rimanda"), StatoTraguardo::Rimandato)
                                        };
                                        if pulsante_nudo(ui, tema, etichetta_rim).clicked() {
                                            azioni.push(Azione::StatoTraguardo {
                                                id: tr.id.clone(),
                                                stato: prossimo_stato,
                                            });
                                        }
                                        // Segna completato / da fare
                                        let (etichetta_ok, stato_ok) = if tr.stato == StatoTraguardo::Completato {
                                            ("↺", StatoTraguardo::DaFare)
                                        } else {
                                            ("✓", StatoTraguardo::Completato)
                                        };
                                        if ui
                                            .add(egui::Button::new(etichetta_ok).corner_radius(CornerRadius::same(6)))
                                            .on_hover_text(if tr.stato == StatoTraguardo::Completato {
                                                t("Segna come da fare")
                                            } else {
                                                t("Segna come completato")
                                            })
                                            .clicked()
                                        {
                                            azioni.push(Azione::StatoTraguardo {
                                                id: tr.id.clone(),
                                                stato: stato_ok,
                                            });
                                        }
                                        // Lavora su questo traguardo in Chat
                                        if !rimandato {
                                            if pulsante(ui, if agganciato { t("In chat") } else { t("Lavora →") }, libero && !agganciato).clicked() {
                                                azioni.push(Azione::LavoraSuTraguardo {
                                                    id: tr.id.clone(),
                                                    titolo: tr.titolo.clone(),
                                                });
                                            }
                                        }
                                    });
                                });

                                if !tr.descrizione.is_empty() {
                                    ui.add_space(2.0);
                                    tenue(ui, tema, &tr.descrizione);
                                }

                                if !tr.pagine.is_empty() {
                                    ui.add_space(3.0);
                                    ui.horizontal_wrapped(|ui| {
                                        tenue(ui, tema, t("Pagine:"));
                                        for pag in &tr.pagine {
                                            if sessione.quadro.esiste(pag) {
                                                if ui.link(RichText::new(pag).size(12.0)).clicked() {
                                                    azioni.push(Azione::Scegli(Selezione::Pagina(pag.clone())));
                                                }
                                            } else {
                                                ui.label(RichText::new(pag).color(tema.tenue).size(12.0));
                                            }
                                        }
                                    });
                                }
                            });
                        ui.add_space(4.0);
                    }
                });
                ui.add_space(10.0);
            }
        });
    });
}
