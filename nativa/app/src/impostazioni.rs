//! La finestra delle impostazioni dell'agente: quale agente CLI, quale modello e quanto impegno,
//! in generale e per ogni tipo di lavoro.

use eframe::egui::{self, Align2, RichText, Ui};
use pagine_motore::agenti::TipoLavoro;

use crate::lingua::t;
use crate::pezzi::{pulsante, pulsante_pieno, riquadro, tenue, Azione};
use crate::stato::{Scelta, Sessione};
use crate::tema::Tema;

/// Gli agenti CLI selezionabili.
const AGENTI: [(&str, &'static str); 3] = [
    ("agy", "Antigravity (agy)"),
    ("claude", "Claude Code"),
    ("finto", "Finto"),
];

/// I modelli proposti per Claude Code. Il primo, vuoto, lascia decidere a chi sta sopra.
const MODELLI_CLAUDE: [(&str, &'static str); 4] =
    [("haiku", "Haiku"), ("sonnet", "Sonnet"), ("opus", "Opus"), ("fable", "Fable")];

/// I modelli proposti per Antigravity CLI (`agy`).
const MODELLI_AGY: [(&str, &'static str); 8] = [
    ("gemini-4-neon-high", "Gemini 4 Neon High"),
    ("gemini-4-neon-medium", "Gemini 4 Neon Medium"),
    ("gemini-4-neon-low", "Gemini 4 Neon Low"),
    ("gemini-4-carbon-high", "Gemini 4 Carbon High"),
    ("gemini-4-carbon-medium", "Gemini 4 Carbon Medium"),
    ("gemini-4-hydrogen-medium", "Gemini 4 Hydrogen Medium"),
    ("claude-opus-5-5-high", "Claude Opus 5.5 High"),
    ("claude-sonnet-5-5-medium", "Claude Sonnet 5.5 Medium"),
];

const IMPEGNI: [(&str, &'static str); 5] =
    [("low", "Basso"), ("medium", "Medio"), ("high", "Alto"), ("xhigh", "Molto alto"), ("max", "Massimo")];

fn modelli_di(tipo: &str) -> &'static [(&'static str, &'static str)] {
    match tipo {
        "agy" | "antigravity" | "gemini" => &MODELLI_AGY,
        _ => &MODELLI_CLAUDE,
    }
}

fn prefisso_modello(tipo: &str) -> &'static str {
    match tipo {
        "agy" | "antigravity" | "gemini" => "gemini-",
        _ => "claude-",
    }
}

fn nome_di(valore: &str, elenco: &[(&str, &'static str)], vuoto: &str) -> String {
    if valore.is_empty() {
        return vuoto.to_string();
    }
    elenco.iter().find(|(v, _)| *v == valore).map(|(_, n)| t(n).to_string()).unwrap_or_else(|| valore.to_string())
}

/// Le due scelte di una riga: modello e impegno. `vuoto` è il nome della scelta «non decido qui».
fn scelte(ui: &mut Ui, id: &str, scelta: &mut Scelta, vuoto: &str, modelli: &[(&str, &'static str)], prefisso: &str) {
    let personalizzato = !scelta.modello.is_empty() && !modelli.iter().any(|(v, _)| *v == scelta.modello);

    egui::ComboBox::from_id_salt((id, "modello"))
        .width(195.0)
        .selected_text(if personalizzato { t("Altro").to_string() } else { nome_di(&scelta.modello, modelli, vuoto) })
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut scelta.modello, String::new(), vuoto);
            for (valore, nome) in modelli {
                ui.selectable_value(&mut scelta.modello, (*valore).to_string(), *nome);
            }
            if ui.selectable_label(personalizzato, t("Altro…")).clicked() && !personalizzato {
                scelta.modello = prefisso.to_string();
            }
        });

    egui::ComboBox::from_id_salt((id, "impegno"))
        .width(130.0)
        .selected_text(nome_di(&scelta.impegno, &IMPEGNI, vuoto))
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut scelta.impegno, String::new(), vuoto);
            for (valore, nome) in IMPEGNI {
                ui.selectable_value(&mut scelta.impegno, valore.to_string(), t(nome));
            }
        });

    if personalizzato {
        ui.end_row();
        ui.label("");
        ui.add(egui::TextEdit::singleline(&mut scelta.modello).hint_text(t("nome completo del modello")).desired_width(195.0));
        ui.label("");
    }
}

pub fn finestra(ctx: &egui::Context, tema: &Tema, sessione: &mut Sessione, azioni: &mut Vec<Azione>) {
    let Some(bozza) = sessione.impostazioni.as_mut() else { return };

    egui::Window::new(t("Impostazioni dell'agente"))
        // L'identità della finestra non dipende dalla lingua.
        .id(egui::Id::unique("Impostazioni dell'agente"))
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            ui.set_width(570.0);
            tenue(ui, tema, t("Quale agente usare (Antigravity agy o Claude Code), il modello e quanto deve impegnarsi."));
            ui.add_space(6.0);

            let tipo_prec = bozza.tipo.clone();
            ui.horizontal(|ui| {
                ui.label(RichText::new(t("Agente")).strong());
                ui.add_space(8.0);
                egui::ComboBox::from_id_salt("tipo-agente")
                    .width(200.0)
                    .selected_text(nome_di(&bozza.tipo, &AGENTI, "Claude Code"))
                    .show_ui(ui, |ui| {
                        for (valore, nome) in AGENTI {
                            ui.selectable_value(&mut bozza.tipo, valore.to_string(), t(nome));
                        }
                    });
            });
            if bozza.tipo != tipo_prec {
                let modelli_prec = modelli_di(&tipo_prec);
                let pulisci = |scelta: &mut Scelta| {
                    if modelli_prec.iter().any(|(v, _)| *v == scelta.modello) {
                        scelta.modello.clear();
                    }
                };
                pulisci(&mut bozza.generale);
                for (_, s) in bozza.lavori.iter_mut() {
                    pulisci(s);
                }
            }
            ui.add_space(8.0);

            let finto = bozza.tipo == "finto";
            if finto {
                riquadro(ui, tema.fondo_avviso, |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(t("Questo progetto usa l'agente finto, che non chiama nessun modello: qui le scelte non hanno effetto."))
                                .color(tema.avviso),
                        )
                        .wrap(),
                    );
                });
                ui.add_space(6.0);
            }

            let modelli = modelli_di(&bozza.tipo);
            let prefisso = prefisso_modello(&bozza.tipo);

            egui::Grid::new("impostazioni-agente").num_columns(3).spacing([12.0, 8.0]).show(ui, |ui| {
                ui.label("");
                ui.label(RichText::new(t("Modello")).color(tema.tenue).size(12.0));
                ui.label(RichText::new(t("Impegno")).color(tema.tenue).size(12.0));
                ui.end_row();

                ui.label(RichText::new(t("In generale")).strong());
                scelte(ui, "generale", &mut bozza.generale, t("Predefinito"), modelli, prefisso);
                ui.end_row();

                ui.label("");
                ui.end_row();

                for (lavoro, scelta) in bozza.lavori.iter_mut() {
                    ui.label(t(lavoro.nome()));
                    scelte(ui, lavoro.chiave(), scelta, t("Come in generale"), modelli, prefisso);
                    ui.end_row();
                }
            });

            ui.add_space(8.0);
            tenue(ui, tema, consiglio(bozza_ha_scelte(&bozza.lavori)));
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if pulsante_pieno(ui, tema, t("Salva"), true).clicked() {
                    azioni.push(Azione::SalvaImpostazioni);
                }
                if pulsante(ui, t("Annulla"), true).clicked() {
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
        t("«Predefinito» lascia decidere all'agente. Le scelte valgono dal prossimo lavoro.")
    } else {
        t("Un'idea: un modello veloce a impegno basso per la chat, uno forte a impegno alto per il codice.")
    }
}
