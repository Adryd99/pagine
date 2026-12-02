//! La barra in alto: mostra subito se ci sono modifiche manuali nelle pagine rispetto
//! all'ultimo sync col codice, permette di vedere il diff esatto (− / +) e di applicarle
//! al codice con un click.

use eframe::egui::{self, RichText, Ui};
use pagine_motore::snapshot::AzioneDiff;

use crate::lingua::{inglese, t};
use crate::pezzi::{chip, pulsante_nudo, pulsante_pieno, riquadro, tenue, Azione};
use crate::stato::{Lavoro, Selezione, Sessione};
use crate::tema::Tema;

pub fn barra(ui: &mut Ui, tema: &Tema, sessione: &mut Sessione, azioni: &mut Vec<Azione>) {
    let occupato = sessione.in_corso.is_some();
    let in_build = matches!(
        sessione.in_corso,
        Some(Lavoro::BuildDiff)
            | Some(Lavoro::AnalizzaCodice)
            | Some(Lavoro::Build)
            | Some(Lavoro::InitGdd(_))
            | Some(Lavoro::RigeneraRoadmap)
    );
    let quante = sessione.quadro.diff.voci.len();
    let ha_dettagli = quante > 0 || sessione.esito_diff.is_some() || sessione.errore_build.is_some() || in_build;

    ui.horizontal(|ui| {
        ui.add_space(8.0);

        if in_build {
            ui.spinner();
            let msg = if sessione.stato_lavoro.is_empty() {
                t("Build in corso…")
            } else {
                sessione.stato_lavoro.as_str()
            };
            ui.label(RichText::new(msg).strong().size(13.0));
            if let Some(inizio) = sessione.inizio_lavoro {
                let sec = inizio.elapsed().as_secs();
                tenue(ui, tema, format!("{:02}:{:02}", sec / 60, sec % 60));
            }
            if sessione.interruzione_richiesta() {
                ui.label(RichText::new(t("Interrompo…")).color(tema.avviso));
            } else if ui
                .add(egui::Button::new(RichText::new(t("Interrompi")).color(tema.errore).strong()))
                .clicked()
            {
                azioni.push(Azione::InterrompiBuild);
            }
        } else if quante > 0 {
            let etichetta = if quante == 1 {
                t("🔨 Applica 1 modifica al codice").to_string()
            } else if inglese() {
                format!("🔨 Apply {quante} page changes to code")
            } else {
                format!("🔨 Applica {quante} modifiche al codice")
            };
            if pulsante_pieno(ui, tema, &etichetta, !occupato).clicked() {
                azioni.push(Azione::BuildDiff);
            }
            if pulsante_nudo(ui, tema, t("Segna allineate"))
                .on_hover_text(t("Aggiorna lo snapshot senza riscrivere il codice (utile dopo piccoli ritocchi testuali)."))
                .clicked()
                && !occupato
            {
                azioni.push(Azione::AllineaSnapshot);
            }
        } else {
            chip(ui, t("Pagine e codice sincronizzati"), tema.bene);
            if let Some(rm) = &sessione.quadro.roadmap {
                let (fatti, totali) = rm.avanzamento();
                if totali > 0 {
                    let pct = (rm.frazione() * 100.0).round() as u32;
                    tenue(
                        ui,
                        tema,
                        if inglese() {
                            format!("Roadmap: {fatti}/{totali} ({pct}%)")
                        } else {
                            format!("Roadmap: {fatti}/{totali} ({pct}%)")
                        },
                    );
                }
            }
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(8.0);
            if ha_dettagli {
                let etichetta = if sessione.build_aperta {
                    t("Nascondi")
                } else if quante > 0 {
                    t("Mostra diff")
                } else {
                    t("Ultima build")
                };
                if pulsante_nudo(ui, tema, etichetta).clicked() {
                    sessione.build_aperta = !sessione.build_aperta;
                }
            }
            if let Some(attiva) = &sessione.kimodo_attivo {
                let tot = sessione.kimodo_totali.max(1);
                let num = (sessione.kimodo_fatti + 1).min(tot);
                let sec = sessione.kimodo_inizio.map(|i| i.elapsed().as_secs()).unwrap_or(0);
                if ui
                    .link(
                        RichText::new(format!("Kimodo: {} ({num}/{tot}) {:02}:{:02}", attiva.nome, sec / 60, sec % 60))
                            .size(12.0)
                            .color(tema.accento),
                    )
                    .clicked()
                {
                    azioni.push(Azione::Scegli(Selezione::Asset));
                }
                ui.spinner();
            }
        });
    });

    if !(sessione.build_aperta && ha_dettagli) {
        return;
    }

    ui.separator();
    egui::ScrollArea::vertical().max_height(240.0).auto_shrink([false, true]).show(ui, |ui| {
        if let Some(errore) = &sessione.errore_build {
            riquadro(ui, tema.fondo_errore, |ui| {
                ui.add(egui::Label::new(RichText::new(errore).color(tema.errore)).wrap());
            });
            ui.add_space(4.0);
        }

        if in_build && !sessione.log_lavoro.is_empty() {
            riquadro(ui, tema.incavo, |ui| {
                let inizio = sessione.log_lavoro.len().saturating_sub(12);
                for riga in &sessione.log_lavoro[inizio..] {
                    ui.add(egui::Label::new(RichText::new(riga).color(tema.tenue).size(12.0)).wrap());
                }
            });
            ui.add_space(4.0);
        }

        // Diff pendente da applicare al codice
        if !sessione.quadro.diff.vuoto() {
            tenue(
                ui,
                tema,
                t("Modifiche manuali nelle pagine pronte per la Build chirurgica (solo il codice impattato verrà aggiornato):"),
            );
            ui.add_space(4.0);
            for voce in &sessione.quadro.diff.voci {
                let (segno, colore) = match voce.azione {
                    AzioneDiff::Aggiunta => (t("nuova"), tema.bene),
                    AzioneDiff::Modificata => (t("modificata"), tema.avviso),
                    AzioneDiff::Rimossa => (t("rimossa"), tema.errore),
                };
                riquadro(ui, tema.incavo, |ui| {
                    ui.horizontal(|ui| {
                        chip(ui, segno, colore);
                        if voce.azione != AzioneDiff::Rimossa && sessione.quadro.esiste(&voce.id) {
                            if ui.link(RichText::new(&voce.id).strong()).clicked() {
                                azioni.push(Azione::Scegli(Selezione::Pagina(voce.id.clone())));
                            }
                        } else {
                            ui.label(RichText::new(&voce.id).strong());
                        }
                        if voce.documento {
                            chip(ui, t("documento"), tema.tenue);
                        }
                    });
                    if !voce.righe.is_empty() {
                        for riga in voce.righe.lines().take(6) {
                            let c = if riga.starts_with('+') {
                                tema.bene
                            } else if riga.starts_with('−') {
                                tema.errore
                            } else {
                                tema.tenue
                            };
                            ui.add(egui::Label::new(RichText::new(riga).color(c).size(12.0)).wrap());
                        }
                    }
                });
                ui.add_space(3.0);
            }
        }

        // Esito dell'ultima build chirurgica completata
        if let Some(esito) = &sessione.esito_diff {
            riquadro(ui, tema.incavo, |ui| {
                ui.label(RichText::new(t("Ultima build da diff completata")).strong().color(tema.bene));
                if !esito.risposta.is_empty() {
                    ui.add(egui::Label::new(esito.risposta.as_str()).wrap());
                }
                if !esito.file_codice.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        tenue(ui, tema, t("File codice aggiornati:"));
                        for f in &esito.file_codice {
                            if ui.link(RichText::new(f).monospace().size(11.5)).clicked() {
                                azioni.push(Azione::ApriFileBuild(f.clone()));
                                azioni.push(Azione::Scegli(Selezione::Build));
                            }
                        }
                    });
                }
                if !esito.roadmap_aggiornata.is_empty() {
                    tenue(ui, tema, format!("Roadmap: {}", esito.roadmap_aggiornata.join(" · ")));
                }
            });
        }
    });
    ui.add_space(4.0);
}
