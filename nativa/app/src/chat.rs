//! La chat unificata Chat-First: parli normalmente con l'AI del gioco.
//! L'agente lavora direttamente sul codice (con piena visione) e il passo di Sync
//! aggiorna automaticamente le Pagine umane e l'avanzamento della Roadmap.

use eframe::egui::{self, CornerRadius, Margin, RichText, Stroke, Ui};
use pagine_motore::chat::VoceChat;

use crate::lingua::{inglese, t, t_dinamico};
use crate::pezzi::{chip, pulsante, pulsante_pieno, riquadro, tenue, Azione};
use crate::stato::{Lavoro, Selezione, Sessione};
use crate::tema::Tema;

fn nome_file(percorso: &str) -> &str {
    percorso.rsplit(['/', '\\']).next().unwrap_or(percorso)
}

fn fumetto(ui: &mut Ui, tema: &Tema, testo: &str, allegati: &[String], traguardo: Option<&str>) {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
        egui::Frame::new()
            .fill(tema.accento)
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::symmetric(10, 7))
            .show(ui, |ui| {
                ui.set_max_width(ui.available_width() - 24.0);
                ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                    if let Some(tr) = traguardo {
                        ui.label(RichText::new(format!("🎯 {tr}")).color(tema.su_accento).size(11.0).strong());
                    }
                    ui.add(egui::Label::new(RichText::new(testo).color(tema.su_accento)).wrap());
                    for allegato in allegati {
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!("{}: {}", t("Allegato"), nome_file(allegato)))
                                    .color(tema.su_accento)
                                    .size(11.5)
                                    .italics(),
                            )
                            .wrap(),
                        );
                    }
                });
            });
    });
}

fn risposta(ui: &mut Ui, tema: &Tema, voce: &VoceChat, azioni: &mut Vec<Azione>) {
    egui::Frame::new()
        .fill(tema.scheda)
        .stroke(Stroke::new(1.0, tema.bordo))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if voce.annullato {
                ui.multiply_opacity(0.55);
            }
            if !voce.risposta.is_empty() {
                ui.add(egui::Label::new(voce.risposta.as_str()).wrap());
            } else if voce.modifiche.is_empty() && voce.file_codice.is_empty() {
                tenue(ui, tema, t("Nessuna risposta."));
            }

            // File di codice toccati
            if !voce.file_codice.is_empty() {
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    chip(ui, t("codice"), tema.tenue);
                    for f in voce.file_codice.iter().take(4) {
                        if ui.link(RichText::new(nome_file(f)).monospace().size(11.5)).on_hover_text(f).clicked() {
                            azioni.push(Azione::ApriFileBuild(f.clone()));
                            azioni.push(Azione::Scegli(Selezione::Build));
                        }
                    }
                    if voce.file_codice.len() > 4 {
                        tenue(ui, tema, format!("+{}", voce.file_codice.len() - 4));
                    }
                });
            }

            // Pagine umane sincronizzate
            for modifica in &voce.modifiche {
                ui.add_space(3.0);
                riquadro(ui, tema.incavo, |ui| {
                    let eliminata = modifica.azione == "eliminata";
                    ui.horizontal(|ui| {
                        let colore = match modifica.azione.as_str() {
                            "creata" => tema.bene,
                            "eliminata" => tema.errore,
                            "riscritta" => tema.avviso,
                            _ => tema.accento,
                        };
                        chip(ui, &t_dinamico(&modifica.azione), colore);
                        if voce.annullato || eliminata {
                            tenue(ui, tema, modifica.pagina.clone());
                        } else if ui.link(&modifica.pagina).clicked() {
                            azioni.push(Azione::Scegli(Selezione::Pagina(modifica.pagina.clone())));
                        }
                    });
                    let cosa = if eliminata { t("Pagina eliminata.").to_string() } else { modifica.aggiunta.clone() };
                    if !cosa.is_empty() {
                        ui.add(egui::Label::new(RichText::new(cosa).color(tema.tenue).size(12.0)).wrap());
                    }
                });
            }

            // Traguardi Roadmap avanzati
            if !voce.aggiornamenti_roadmap.is_empty() {
                ui.add_space(4.0);
                riquadro(ui, tema.incavo, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        chip(ui, "Roadmap", tema.bene);
                        for agg in &voce.aggiornamenti_roadmap {
                            ui.label(RichText::new(agg).size(12.0).color(tema.bene));
                        }
                    });
                });
            }
        });
}

fn allegati_in_attesa(ui: &mut Ui, tema: &Tema, sessione: &mut Sessione) {
    if sessione.allegati_chat.is_empty() {
        return;
    }
    let mut da_togliere = None;
    ui.horizontal_wrapped(|ui| {
        for (i, percorso) in sessione.allegati_chat.iter().enumerate() {
            let nome = percorso.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            egui::Frame::new()
                .fill(tema.incavo)
                .stroke(Stroke::new(1.0, tema.bordo))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(8, 3))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(nome).size(12.0));
                        if ui
                            .add(egui::Button::new(RichText::new(t("togli")).color(tema.tenue).size(11.0)).frame(false))
                            .on_hover_text(percorso.display().to_string())
                            .clicked()
                        {
                            da_togliere = Some(i);
                        }
                    });
                });
        }
    });
    if let Some(i) = da_togliere {
        sessione.allegati_chat.remove(i);
    }
}

pub fn chat(ui: &mut Ui, tema: &Tema, sessione: &mut Sessione, azioni: &mut Vec<Azione>) {
    let in_attesa = match &sessione.in_corso {
        Some(Lavoro::Chat { testo, allegati }) => Some((testo.clone(), allegati.clone())),
        _ => None,
    };
    let libero = sessione.in_corso.is_none();
    let vuota = sessione.quadro.storia.is_empty() && in_attesa.is_none();

    egui::Frame::new()
        .fill(tema.pannello)
        .stroke(Stroke::new(1.0, tema.bordo))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            let spazio = ui.available_size();
            ui.set_min_size(spazio);
            ui.set_max_size(spazio);

            // 1. Intestazione fissa in alto con contesto attivo (Traguardo Roadmap o Pagina aperta)
            egui::Panel::top("chat-testa")
                .resizable(false)
                .show_separator_line(false)
                .frame(egui::Frame::new().inner_margin(Margin { bottom: 6, ..Margin::ZERO }))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Chat").strong().size(14.0));
                        if let Some((_, titolo)) = &sessione.traguardo_attivo {
                            chip(ui, &format!("🎯 {titolo}"), tema.accento);
                            if ui
                                .add(egui::Button::new(RichText::new("×").color(tema.tenue)).frame(false))
                                .on_hover_text(t("Sgancia il traguardo"))
                                .clicked()
                            {
                                azioni.push(Azione::SganciaTraguardo);
                            }
                        } else if let Selezione::Pagina(id) = &sessione.selezione {
                            chip(ui, &if inglese() { format!("on {id}") } else { format!("su {id}") }, tema.tenue);
                        } else {
                            chip(ui, t("progetto"), tema.tenue);
                        }
                    });
                });

            // 2. Compositore sempre ancorato in basso (mai spinto fuori schermo!)
            egui::Panel::bottom("chat-input")
                .resizable(false)
                .show_separator_line(false)
                .frame(egui::Frame::new().inner_margin(Margin { top: 6, ..Margin::ZERO }))
                .show(ui, |ui| {
                    if let Some(err) = sessione.errore_chat.clone() {
                        let mut chiudi_err = false;
                        riquadro(ui, tema.fondo_errore, |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("chat-errore-scroll")
                                .max_height(80.0)
                                .auto_shrink([false, true])
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.add(egui::Label::new(RichText::new(&err).color(tema.errore).size(12.0)).wrap());
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                                            if ui
                                                .add(egui::Button::new(RichText::new("×").color(tema.errore).strong()).frame(false))
                                                .clicked()
                                            {
                                                chiudi_err = true;
                                            }
                                        });
                                    });
                                });
                        });
                        if chiudi_err {
                            sessione.errore_chat = None;
                        }
                        ui.add_space(4.0);
                    }

                    // Avviso discreto se ci sono modifiche manuali nelle pagine non ancora applicate
                    let quante_diff = sessione.quadro.diff.voci.len();
                    if quante_diff > 0 {
                        riquadro(ui, tema.fondo_avviso, |ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(if inglese() {
                                        format!("{quante_diff} manual page edit(s) pending: they will be included, or click Apply above.")
                                    } else {
                                        format!("Hai {quante_diff} modifiche manuali nelle pagine: verranno incluse, oppure premi Applica in alto.")
                                    })
                                    .color(tema.avviso)
                                    .size(11.5),
                                )
                                .wrap(),
                            );
                        });
                        ui.add_space(4.0);
                    }

                    allegati_in_attesa(ui, tema, sessione);

                    // Area input con altezza massima e scroll interno: i prompt lunghi non escono mai dallo schermo.
                    let mut invio = false;
                    egui::ScrollArea::vertical()
                        .id_salt("chat-input-scroll")
                        .max_height(130.0)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            let campo = ui.add_enabled(
                                libero,
                                egui::TextEdit::multiline(&mut sessione.testo_chat)
                                    .desired_width(f32::INFINITY)
                                    .desired_rows(3)
                                    .hint_text(if sessione.traguardo_attivo.is_some() {
                                        t("Descrivi dettagli o premi Invio per sviluppare questo traguardo…")
                                    } else {
                                        t("Scrivi cosa vuoi costruire, cambiare o chiedere…")
                                    }),
                            );
                            invio = campo.has_focus()
                                && ui.input(|i| i.key_pressed(egui::Key::Enter) && !i.modifiers.shift);
                        });
                    if invio {
                        sessione.testo_chat = sessione.testo_chat.trim_end_matches('\n').to_string();
                    }

                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if pulsante(ui, t("Allega"), libero).clicked() {
                            if let Some(file) = rfd::FileDialog::new().set_title(t("Allega file")).pick_files() {
                                for f in file {
                                    if !sessione.allegati_chat.contains(&f) {
                                        sessione.allegati_chat.push(f);
                                    }
                                }
                            }
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let puo_inviare =
                                libero && (!sessione.testo_chat.trim().is_empty() || !sessione.allegati_chat.is_empty());
                            if (pulsante_pieno(ui, tema, t("Invia"), puo_inviare).clicked() || (invio && puo_inviare))
                                && puo_inviare
                            {
                                let testo = std::mem::take(&mut sessione.testo_chat);
                                azioni.push(Azione::Chat(testo));
                            }
                        });
                    });
                });

            // 3. Cronologia messaggi: occupa esattamente lo spazio centrale rimanente, con scroll verticale.
            egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| {
                if vuota {
                    ui.add_space(6.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(t(
                                "Parla normalmente con l'AI per progettare o sviluppare il gioco: lavora direttamente sul codice e tiene aggiornate da sola le Pagine descrittive e la Roadmap.",
                            ))
                            .color(tema.tenue)
                            .size(12.5),
                        )
                        .wrap(),
                    );
                } else {
                    egui::ScrollArea::vertical()
                        .id_salt("chat-storia-scroll")
                        .auto_shrink([false, false])
                        .stick_to_bottom(true)
                        .show(ui, |ui| {
                            for voce in &sessione.quadro.storia {
                                fumetto(ui, tema, &voce.messaggio, &voce.allegati, voce.traguardo.as_deref());
                                ui.add_space(3.0);
                                risposta(ui, tema, voce, azioni);
                                ui.add_space(6.0);
                            }
                            if let Some((testo, allegati)) = &in_attesa {
                                let nomi: Vec<String> = allegati.iter().map(|p| p.to_string_lossy().into_owned()).collect();
                                let tr = sessione.traguardo_attivo.as_ref().map(|(_, t)| t.as_str());
                                fumetto(ui, tema, testo, &nomi, tr);
                                ui.add_space(4.0);
                                riquadro(ui, tema.incavo, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spinner();
                                        let msg = if sessione.stato_lavoro.is_empty() {
                                            t("L'agente sta lavorando…")
                                        } else {
                                            sessione.stato_lavoro.as_str()
                                        };
                                        ui.add(egui::Label::new(RichText::new(msg).strong().size(12.5)).wrap());
                                    });
                                    ui.horizontal(|ui| {
                                        if let Some(inizio) = sessione.inizio_lavoro {
                                            let sec = inizio.elapsed().as_secs();
                                            tenue(ui, tema, format!("{:02}:{:02}", sec / 60, sec % 60));
                                        }
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            if sessione.interruzione_richiesta() {
                                                ui.label(RichText::new(t("Interrompo…")).color(tema.avviso).size(11.5));
                                            } else if ui
                                                .add(
                                                    egui::Button::new(RichText::new(t("Interrompi")).color(tema.errore).size(11.5))
                                                        .frame(false),
                                                )
                                                .clicked()
                                            {
                                                azioni.push(Azione::InterrompiBuild);
                                            }
                                        });
                                    });
                                    if !sessione.log_lavoro.is_empty() {
                                        ui.add_space(3.0);
                                        let inizio = sessione.log_lavoro.len().saturating_sub(8);
                                        for riga in &sessione.log_lavoro[inizio..] {
                                            ui.add(
                                                egui::Label::new(RichText::new(riga).color(tema.tenue).size(11.5)).wrap(),
                                            );
                                        }
                                    }
                                });
                            }
                        });
                }
            });
        });
}
