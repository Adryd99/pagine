//! La finestra delle impostazioni dell'agente: quale modello e quanto impegno,
//! in generale e per ogni tipo di lavoro.

use eframe::egui::{self, Align2, RichText, Ui};
use pagine_motore::agenti::TipoLavoro;

use crate::pezzi::{pulsante, pulsante_pieno, riquadro, tenue, Azione};
use crate::stato::{Scelta, Sessione};
use crate::tema::Tema;

/// I modelli proposti. Il primo, vuoto, lascia decidere a chi sta sopra.
const MODELLI: [(&str, &str); 4] = [("haiku", "Haiku"), ("sonnet", "Sonnet"), ("opus", "Opus"), ("fable", "Fable")];

const IMPEGNI: [(&str, &str); 5] =
    [("low", "Basso"), ("medium", "Medio"), ("high", "Alto"), ("xhigh", "Molto alto"), ("max", "Massimo")];

fn nome_di(valore: &str, elenco: &[(&str, &str)], vuoto: &str) -> String {
    if valore.is_empty() {
        return vuoto.to_string();
    }
    elenco.iter().find(|(v, _)| *v == valore).map(|(_, n)| n.to_string()).unwrap_or_else(|| valore.to_string())
}

/// Le due scelte di una riga: modello e impegno. `vuoto` è il nome della scelta «non decido qui».
fn scelte(ui: &mut Ui, id: &str, scelta: &mut Scelta, vuoto: &str) {
    let personalizzato = !scelta.modello.is_empty() && !MODELLI.iter().any(|(v, _)| *v == scelta.modello);

    egui::ComboBox::from_id_salt((id, "modello"))
        .width(150.0)
        .selected_text(if personalizzato { "Altro".to_string() } else { nome_di(&scelta.modello, &MODELLI, vuoto) })
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut scelta.modello, String::new(), vuoto);
            for (valore, nome) in MODELLI {
                ui.selectable_value(&mut scelta.modello, valore.to_string(), nome);
            }
            if ui.selectable_label(personalizzato, "Altro…").clicked() && !personalizzato {
                scelta.modello = "claude-".to_string();
            }
        });

    egui::ComboBox::from_id_salt((id, "impegno"))
        .width(130.0)
        .selected_text(nome_di(&scelta.impegno, &IMPEGNI, vuoto))
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut scelta.impegno, String::new(), vuoto);
            for (valore, nome) in IMPEGNI {
                ui.selectable_value(&mut scelta.impegno, valore.to_string(), nome);
            }
        });

    if personalizzato {
        ui.end_row();
        ui.label("");
        ui.add(egui::TextEdit::singleline(&mut scelta.modello).hint_text("nome completo del modello").desired_width(150.0));
        ui.label("");
    }
}

pub fn finestra(ctx: &egui::Context, tema: &Tema, sessione: &mut Sessione, azioni: &mut Vec<Azione>) {
    let finto = sessione.quadro.tipo_agente == "finto";
    let Some(bozza) = sessione.impostazioni.as_mut() else { return };

    egui::Window::new("Impostazioni dell'agente")
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            ui.set_width(520.0);
            tenue(ui, tema, "Quale modello di Claude Code usare, e quanto deve impegnarsi.");
            ui.add_space(6.0);

            if finto {
                riquadro(ui, tema.fondo_avviso, |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new("Questo progetto usa l'agente finto, che non chiama nessun modello: qui le scelte non hanno effetto.")
                                .color(tema.avviso),
                        )
                        .wrap(),
                    );
                });
                ui.add_space(6.0);
            }

            egui::Grid::new("impostazioni-agente").num_columns(3).spacing([12.0, 8.0]).show(ui, |ui| {
                ui.label("");
                ui.label(RichText::new("Modello").color(tema.tenue).size(12.0));
                ui.label(RichText::new("Impegno").color(tema.tenue).size(12.0));
                ui.end_row();

                ui.label(RichText::new("In generale").strong());
                scelte(ui, "generale", &mut bozza.generale, "Predefinito");
                ui.end_row();

                ui.label("");
                ui.end_row();

                for (lavoro, scelta) in bozza.lavori.iter_mut() {
                    ui.label(lavoro.nome());
                    scelte(ui, lavoro.chiave(), scelta, "Come in generale");
                    ui.end_row();
                }
            });

            ui.add_space(8.0);
            tenue(ui, tema, consiglio(bozza_ha_scelte(&bozza.lavori)));
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if pulsante_pieno(ui, tema, "Salva", true).clicked() {
                    azioni.push(Azione::SalvaImpostazioni);
                }
                if pulsante(ui, "Annulla", true).clicked() {
                    azioni.push(Azione::ChiudiImpostazioni);
                }
            });
        });
}

fn bozza_ha_scelte(lavori: &[(TipoLavoro, Scelta)]) -> bool {
    lavori.iter().any(|(_, s)| !s.modello.is_empty() || !s.impegno.is_empty())
}

fn consiglio(con_scelte: bool) -> &'static str {
    if con_scelte {
        "«Predefinito» lascia decidere a Claude Code. Le scelte valgono dal prossimo lavoro."
    } else {
        "Un'idea: un modello veloce a impegno basso per la chat, uno forte a impegno alto per il codice."
    }
}
