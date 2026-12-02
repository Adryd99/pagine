//! La chat: si parla con chi conosce le cose. Con una pagina aperta risponde il responsabile
//! di quella pagina (testo, build, codice). Senza pagine aperte risponde il coordinatore,
//! che vede tutto il progetto e gira le domande alla pagina responsabile.
//! La scheda parte in alto e cresce verso il basso con i messaggi.

use std::collections::BTreeMap;

use eframe::egui::{self, CornerRadius, Margin, RichText, Stroke, Ui};
use pagine_motore::chat::{storia_di, VoceChat};

use crate::lingua::{inglese, scegli, t, t_dinamico};
use crate::pezzi::{chip, pulsante, pulsante_nudo, riquadro, tenue, Azione};
use crate::stato::{chiave_risposta_chat, Lavoro, Selezione, Sessione};
use crate::tema::Tema;

fn nome_file(percorso: &str) -> &str {
    percorso.rsplit(['/', '\\']).next().unwrap_or(percorso)
}

fn fumetto(ui: &mut Ui, tema: &Tema, testo: &str, allegati: &[String]) {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
        egui::Frame::new()
            .fill(tema.accento)
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::symmetric(10, 7))
            .show(ui, |ui| {
                ui.set_max_width(ui.available_width() - 24.0);
                // Dentro il fumetto si torna a scrivere dall'alto in basso: testo, poi allegati.
                ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.add(egui::Label::new(RichText::new(testo).color(tema.su_accento)).wrap());
                    for allegato in allegati {
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!("{}: {}", t("Allegato"), nome_file(allegato))).color(tema.su_accento).size(11.5).italics(),
                            )
                            .wrap(),
                        );
                    }
                });
            });
    });
}

/// Dove si risponde alle domande di un messaggio: solo sull'ultimo, e solo a lavori fermi.
struct Risposte<'a> {
    testi: &'a mut BTreeMap<String, String>,
    attive: bool,
}

fn risposta(ui: &mut Ui, tema: &Tema, voce: &VoceChat, risposte: Risposte, azioni: &mut Vec<Azione>) {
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
            }
            if voce.risposta.is_empty() && voce.modifiche.is_empty() && voce.domande.is_empty() && voce.girate.is_empty() {
                tenue(ui, tema, t("Nessuna risposta."));
            }
            // Le domande che il coordinatore ha girato alle pagine, ognuna con la risposta del responsabile.
            for girata in &voce.girate {
                riquadro(ui, tema.incavo, |ui| {
                    ui.horizontal(|ui| {
                        chip(ui, t("girata a"), tema.accento);
                        if ui.link(&girata.pagina).on_hover_text(t("Apri la pagina: lì puoi continuare il discorso con il suo responsabile.")).clicked() {
                            azioni.push(Azione::Scegli(Selezione::Pagina(girata.pagina.clone())));
                        }
                    });
                    ui.add(egui::Label::new(RichText::new(&girata.domanda).color(tema.tenue).size(12.0).italics()).wrap());
                    ui.add(egui::Label::new(girata.risposta.as_str()).wrap());
                });
            }
            for modifica in &voce.modifiche {
                riquadro(ui, tema.incavo, |ui| {
                    ui.horizontal(|ui| {
                        let colore = if modifica.azione == "creata" { tema.bene } else { tema.accento };
                        chip(ui, &t_dinamico(&modifica.azione), colore);
                        if voce.annullato {
                            tenue(ui, tema, modifica.pagina.clone());
                        } else if ui.link(&modifica.pagina).clicked() {
                            azioni.push(Azione::Scegli(Selezione::Pagina(modifica.pagina.clone())));
                        }
                    });
                    ui.add(egui::Label::new(RichText::new(&modifica.aggiunta).color(tema.tenue).size(12.5)).wrap());
                });
            }
            if !voce.domande.is_empty() {
                riquadro(ui, tema.fondo_avviso, |ui| {
                    ui.label(RichText::new(t("Da chiarire")).color(tema.avviso).strong());
                    for (i, domanda) in voce.domande.iter().enumerate() {
                        ui.add(egui::Label::new(RichText::new(domanda).color(tema.avviso)).wrap());
                        if !risposte.attive {
                            continue;
                        }
                        // Ogni domanda ha la sua casella: la risposta parte già legata a quella domanda.
                        let chiave = chiave_risposta_chat(&voce.id, i);
                        let testo = risposte.testi.entry(chiave.clone()).or_default();
                        let mut manda = false;
                        ui.horizontal(|ui| {
                            let campo = ui.add(
                                egui::TextEdit::singleline(testo).hint_text(t("La tua risposta…")).desired_width(ui.available_width() - 86.0),
                            );
                            manda = campo.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                            manda |= pulsante(ui, t("Rispondi"), !testo.trim().is_empty()).clicked();
                        });
                        if manda && !testo.trim().is_empty() {
                            let messaggio = if inglese() {
                                format!("In reply to “{domanda}”: {}", testo.trim())
                            } else {
                                format!("In risposta a «{domanda}»: {}", testo.trim())
                            };
                            azioni.push(Azione::Chat(messaggio));
                            risposte.testi.remove(&chiave);
                        }
                    }
                });
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                if voce.annullato {
                    tenue(ui, tema, t("Annullato"));
                // Qui «Annulla» toglie le modifiche fatte da un messaggio: in inglese è «Undo».
                } else if !voce.modifiche.is_empty() && pulsante_nudo(ui, tema, scegli("Annulla", "Undo")).clicked() {
                    azioni.push(Azione::AnnullaChat(voce.id.clone()));
                }
            });
        });
}

/// Gli allegati in attesa di partire, ognuno con il suo pulsante per toglierlo.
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
    let argomento = sessione.argomento_chat();
    let in_attesa = match &sessione.in_corso {
        Some(Lavoro::Chat { testo, allegati }) => Some((testo.clone(), allegati.clone())),
        _ => None,
    };
    let libero = sessione.in_corso.is_none();
    let quante = storia_di(&sessione.quadro.storia, argomento.as_deref()).len();
    let vuota = quante == 0 && in_attesa.is_none();
    let altezza_massima = ui.available_height();

    // La scheda parte in alto e cresce verso il basso. Quando riempie la colonna,
    // i messaggi scorrono al suo interno.
    egui::Frame::new()
        .fill(tema.pannello)
        .stroke(Stroke::new(1.0, tema.bordo))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());

            ui.horizontal(|ui| {
                ui.label(RichText::new("Chat").strong().size(14.0));
                match &argomento {
                    Some(id) => chip(ui, &if inglese() { format!("on {id}") } else { format!("su {id}") }, tema.accento),
                    None => chip(ui, t("coordinatore"), tema.tenue),
                }
            });

            if vuota {
                // A chat vuota c'è più spazio per spiegare e per scrivere.
                ui.add_space(4.0);
                let spiegazione = match &argomento {
                    Some(id) if inglese() => format!("Here you talk to the owner of {id}. Ask about the page, the build or the code, think things through together, or say what must change: it gets written into the page."),
                    Some(id) => format!("Qui parli con il responsabile di {id}. Chiedigli della pagina, della build o del codice, ragiona con lui, oppure digli cosa deve cambiare: lo scrive nella pagina."),
                    None => t("Qui parli con il coordinatore, che vede tutto il progetto. Chiedigli a che punto siamo o come stanno insieme le parti: le domande sui dettagli le gira alla pagina responsabile. Se gli dici cosa vuoi costruire, lo scrive nella pagina giusta.").to_string(),
                };
                ui.add(egui::Label::new(RichText::new(spiegazione).color(tema.tenue).size(12.5)).wrap());
                if sessione.quadro.tipo_agente == "finto" {
                    ui.add_space(2.0);
                    riquadro(ui, tema.fondo_avviso, |ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(t("Agente finto: non capisce il linguaggio. Per scrivere usa dominio/pagina: testo. Per chiedere comincia con ?, e al coordinatore ?dominio/pagina: domanda."))
                                    .color(tema.avviso)
                                    .size(12.0),
                            )
                            .wrap(),
                        );
                    });
                }
                ui.add_space(4.0);
            } else {
                egui::ScrollArea::vertical()
                    .max_height((altezza_massima - 190.0).max(120.0))
                    .auto_shrink([false, true])
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        let ultimo = quante.saturating_sub(1);
                        let voci = storia_di(&sessione.quadro.storia, argomento.as_deref());
                        for (i, voce) in voci.into_iter().enumerate() {
                            fumetto(ui, tema, &voce.messaggio, &voce.allegati);
                            let risposte = Risposte { testi: &mut sessione.risposte, attive: i == ultimo && libero && !voce.annullato };
                            risposta(ui, tema, voce, risposte, azioni);
                            ui.add_space(4.0);
                        }
                        if let Some((testo, allegati)) = &in_attesa {
                            let nomi: Vec<String> = allegati.iter().map(|p| p.to_string_lossy().into_owned()).collect();
                            fumetto(ui, tema, testo, &nomi);
                            ui.horizontal(|ui| {
                                ui.spinner();
                                tenue(ui, tema, if argomento.is_some() { t("Ci penso…") } else { t("Il coordinatore ci pensa…") });
                            });
                        }
                    });
            }

            allegati_in_attesa(ui, tema, sessione);

            // La casella è più alta a chat vuota, e cresce con il testo fino a qualche riga.
            let minime = if vuota { 4 } else { 1 };
            let righe = sessione.testo_chat.lines().count().clamp(minime, 8);
            let campo = ui.add(
                egui::TextEdit::multiline(&mut sessione.testo_chat)
                    .hint_text(t("Chiedi o scrivi cosa vuoi, con parole tue…"))
                    .desired_width(f32::INFINITY)
                    .desired_rows(righe)
                    .return_key(egui::KeyboardShortcut::new(egui::Modifiers::SHIFT, egui::Key::Enter)),
            );
            let invio = campo.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter) && !i.modifiers.shift);
            let pronto = libero && (!sessione.testo_chat.trim().is_empty() || !sessione.allegati_chat.is_empty());
            ui.horizontal(|ui| {
                if pulsante(ui, t("Allega"), libero)
                    .on_hover_text(t("Scegli uno o più file. Puoi anche trascinarli sulla finestra."))
                    .clicked()
                {
                    if let Some(scelti) = rfd::FileDialog::new().set_title(t("Allega file")).pick_files() {
                        for percorso in scelti {
                            if !sessione.allegati_chat.contains(&percorso) {
                                sessione.allegati_chat.push(percorso);
                            }
                        }
                    }
                }
                tenue(ui, tema, t("Invio per mandare")).on_hover_text(t("Maiusc+Invio per andare a capo"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let manda = ui.add_enabled(
                        pronto,
                        egui::Button::new(RichText::new(t("Invia")).color(tema.su_accento).strong())
                            .fill(tema.accento)
                            .corner_radius(CornerRadius::same(7)),
                    );
                    if (manda.clicked() || invio) && pronto {
                        azioni.push(Azione::Chat(std::mem::take(&mut sessione.testo_chat).trim().to_string()));
                    }
                });
            });
        });
}
