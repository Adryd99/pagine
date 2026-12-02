//! La colonna di sinistra, nello stile di un IDE: una striscia di strumenti
//! e l'albero del progetto, con un'icona per ogni cartella e per ogni file.

use std::collections::BTreeMap;

use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Rect, Response, RichText, Sense, Ui};
use pagine_motore::blocco::Stato;
use pagine_motore::build::{FileBuild, Origine};

use crate::icone::{self, Strumento, LATO};
use crate::lingua::{inglese, nome_stato, t, t_dinamico};
use crate::pezzi::Azione;
use crate::stato::{Selezione, Sessione};
use crate::tema::{colore_dominio, Tema};

const ALTEZZA_RIGA: f32 = 25.0;
const RIENTRO: f32 = 16.0;

fn pulsante_striscia(ui: &mut Ui, tema: &Tema, quale: Strumento, suggerimento: &str, attivo: bool) -> Response {
    let (rect, risposta) = ui.allocate_exact_size(egui::vec2(36.0, 36.0), Sense::click());
    let p = ui.painter();
    if attivo {
        p.rect_filled(rect, CornerRadius::same(8), tema.accento);
    } else if risposta.hovered() {
        p.rect_filled(rect, CornerRadius::same(8), tema.velo);
    }
    let colore = if attivo { tema.su_accento } else { tema.tenue };
    icone::strumento(p, Rect::from_center_size(rect.center(), egui::vec2(18.0, 18.0)), quale, colore);
    risposta.on_hover_text(suggerimento)
}

/// Il pulsante della lingua: mostra la sigla di quella attuale.
/// Il suggerimento è scritto nella lingua a cui si passa, così lo capisce chi la cerca.
fn pulsante_lingua(ui: &mut Ui, tema: &Tema) -> Response {
    let (rect, risposta) = ui.allocate_exact_size(egui::vec2(36.0, 36.0), Sense::click());
    let p = ui.painter();
    if risposta.hovered() {
        p.rect_filled(rect, CornerRadius::same(8), tema.velo);
    }
    let (sigla, suggerimento) = if inglese() { ("EN", "Passa all'italiano") } else { ("IT", "Switch to English") };
    p.text(rect.center(), Align2::CENTER_CENTER, sigla, FontId::proportional(12.5), tema.tenue);
    risposta.on_hover_text(suggerimento)
}

/// La striscia degli strumenti, come le finestre degli strumenti di un IDE.
pub fn striscia(ui: &mut Ui, tema: &Tema, sessione: &Sessione, azioni: &mut Vec<Azione>) {
    ui.spacing_mut().item_spacing.y = 4.0;
    ui.vertical_centered(|ui| {
        ui.add_space(2.0);
        if pulsante_striscia(ui, tema, Strumento::Roadmap, t("Init & Roadmap"), sessione.selezione == Selezione::Roadmap).clicked() {
            azioni.push(Azione::Scegli(Selezione::Roadmap));
        }
        let su_pagina = matches!(sessione.selezione, Selezione::Pagina(_) | Selezione::Nuova(_));
        if pulsante_striscia(ui, tema, Strumento::Albero, t("Progetto"), su_pagina).clicked() && !su_pagina {
            azioni.push(Azione::Scegli(Selezione::Mappa));
        }
        if pulsante_striscia(ui, tema, Strumento::Mappa, t("Mappa"), sessione.selezione == Selezione::Mappa).clicked() {
            azioni.push(Azione::Scegli(Selezione::Mappa));
        }
        if pulsante_striscia(ui, tema, Strumento::Valori, t("Valori"), sessione.selezione == Selezione::Valori).clicked() {
            azioni.push(Azione::Scegli(Selezione::Valori));
        }
        if pulsante_striscia(ui, tema, Strumento::Asset3d, t("Asset 3D & Kimodo"), sessione.selezione == Selezione::Asset).clicked() {
            azioni.push(Azione::Scegli(Selezione::Asset));
        }
        if pulsante_striscia(ui, tema, Strumento::Codice, t("Build: il codice prodotto"), sessione.selezione == Selezione::Build).clicked() {
            azioni.push(Azione::Scegli(Selezione::Build));
        }
    });
    ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
        ui.add_space(4.0);
        let (icona, testo) =
            if tema.scuro { (Strumento::Sole, t("Passa al tema chiaro")) } else { (Strumento::Luna, t("Passa al tema scuro")) };
        if pulsante_striscia(ui, tema, icona, testo, false).clicked() {
            azioni.push(Azione::CambiaTema);
        }
        if pulsante_lingua(ui, tema).clicked() {
            azioni.push(Azione::CambiaLingua);
        }
        if pulsante_striscia(ui, tema, Strumento::Casa, t("Chiudi il progetto"), false).clicked() {
            azioni.push(Azione::ChiudiProgetto);
        }
        if pulsante_striscia(ui, tema, Strumento::Ingranaggio, t("Impostazioni dell'agente"), sessione.impostazioni.is_some()).clicked() {
            azioni.push(Azione::ApriImpostazioni);
        }
        if pulsante_striscia(ui, tema, Strumento::Esporta, t("Esporta il progetto in un solo testo, senza codice"), false).clicked() {
            azioni.push(Azione::Esporta);
        }
    });
}

enum Icona<'a> {
    Progetto,
    Cartella { colore: Color32, aperta: bool },
    Pagina { dominio: &'a str, stato: Stato },
    Relazione,
    Bollino { lettera: &'static str, colore: Color32, quadrato: bool },
}

struct Riga<'a> {
    livello: usize,
    /// `Some(aperta)` se la riga ha una freccia.
    freccia: Option<bool>,
    icona: Icona<'a>,
    testo: &'a str,
    grassetto: bool,
    attiva: bool,
    /// Un testo piccolo a destra, per esempio il numero di pagine.
    coda: Option<String>,
    /// Un segno a destra: domande aperte o riepilogo da confermare.
    segno: Option<(&'static str, Color32)>,
    suggerimento: String,
}

/// Una riga dell'albero: tutta la larghezza si illumina quando è scelta.
fn riga(ui: &mut Ui, tema: &Tema, r: Riga) -> Response {
    let (rect, risposta) = ui.allocate_exact_size(egui::vec2(ui.available_width(), ALTEZZA_RIGA), Sense::click());
    let p = ui.painter().with_clip_rect(rect);
    let fondo = if r.attiva {
        p.rect_filled(rect, CornerRadius::ZERO, tema.selezione);
        tema.selezione
    } else if risposta.hovered() {
        p.rect_filled(rect, CornerRadius::ZERO, tema.velo);
        tema.pannello
    } else {
        tema.pannello
    };

    let mut x = rect.left() + 8.0 + r.livello as f32 * RIENTRO;
    let centro_y = rect.center().y;
    let riquadro = |x: f32, lato: f32| Rect::from_center_size(egui::pos2(x + lato / 2.0, centro_y), egui::vec2(lato, lato));

    if let Some(aperta) = r.freccia {
        icone::freccia(&p, riquadro(x, 14.0), aperta, tema.tenue);
    }
    x += 16.0;
    let zona = riquadro(x, LATO);
    match r.icona {
        Icona::Progetto => icone::progetto(&p, zona, tema.accento),
        Icona::Cartella { colore, aperta } => icone::cartella(&p, zona, colore, aperta),
        // Un documento ha la sua lettera e nessun puntino: non ha uno stato di costruzione.
        Icona::Pagina { dominio, stato: Stato::Documento } => {
            icone::bollino(&p, zona, colore_dominio(dominio), "D", true, None, fondo)
        }
        Icona::Pagina { dominio, stato } => {
            icone::bollino(&p, zona, colore_dominio(dominio), "P", false, Some(tema.colore_stato(stato)), fondo)
        }
        Icona::Relazione => icone::bollino(&p, zona, tema.relazione, "R", true, None, fondo),
        Icona::Bollino { lettera, colore, quadrato } => icone::bollino(&p, zona, colore, lettera, quadrato, None, fondo),
    }
    x += LATO + 6.0;

    let mut destra = rect.right() - 8.0;
    if let Some(coda) = &r.coda {
        let scritto = p.text(egui::pos2(destra, centro_y), Align2::RIGHT_CENTER, coda, FontId::proportional(11.0), tema.tenue);
        destra = scritto.left() - 6.0;
    }
    if let Some((segno, colore)) = r.segno {
        let scritto = p.text(egui::pos2(destra, centro_y), Align2::RIGHT_CENTER, segno, FontId::proportional(12.0), colore);
        destra = scritto.left() - 6.0;
    }

    let carattere = FontId::proportional(13.0);
    let testo = p.with_clip_rect(Rect::from_min_max(rect.min, egui::pos2(destra, rect.bottom())));
    testo.text(egui::pos2(x, centro_y), Align2::LEFT_CENTER, r.testo, carattere.clone(), tema.inchiostro);
    if r.grassetto {
        // Un secondo passaggio spostato di poco rende il testo più marcato.
        testo.text(egui::pos2(x + 0.5, centro_y), Align2::LEFT_CENTER, r.testo, carattere, tema.inchiostro);
    }

    if r.suggerimento.is_empty() {
        risposta
    } else {
        risposta.on_hover_text(r.suggerimento)
    }
}

/// L'albero del progetto.
pub fn albero(ui: &mut Ui, tema: &Tema, sessione: &mut Sessione, azioni: &mut Vec<Azione>) {
    // Intestazione, con il pulsante per una pagina nuova.
    ui.horizontal(|ui| {
        ui.add_space(10.0);
        ui.label(RichText::new(t("Progetto")).strong().size(13.0));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(6.0);
            if ui.add(egui::Button::new(RichText::new("+").size(16.0).color(tema.tenue)).frame(false)).on_hover_text(t("Nuova pagina")).clicked() {
                sessione.nuova_pagina = Some(String::new());
            }
        });
    });
    ui.separator();

    if let Some(indirizzo) = &mut sessione.nuova_pagina {
        let mut chiudi = false;
        let mut crea = None;
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            let campo = ui.add(
                egui::TextEdit::singleline(indirizzo).hint_text(t("dominio/nome, es. armi/spada")).desired_width(ui.available_width() - 12.0),
            );
            campo.request_focus();
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                chiudi = true;
            } else if ui.input(|i| i.key_pressed(egui::Key::Enter)) && !indirizzo.trim().is_empty() {
                let scritto = indirizzo.trim();
                crea = Some(if scritto.contains('/') { scritto.to_string() } else { format!("generale/{scritto}") });
            }
        });
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            ui.label(RichText::new(t("Invio per creare, Esc per annullare.")).color(tema.tenue).size(11.0));
        });
        ui.separator();
        if let Some(id) = crea {
            azioni.push(Azione::Scegli(Selezione::Nuova(id)));
            chiudi = true;
        }
        if chiudi {
            sessione.nuova_pagina = None;
        }
    }

    let aperta_ora = match &sessione.selezione {
        Selezione::Pagina(id) | Selezione::Nuova(id) => Some(id.clone()),
        _ => None,
    };
    let quadro = &sessione.quadro;
    let mut commuta: Option<String> = None;

    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;

        let nome = quadro.progetto.nome();
        if riga(ui, tema, Riga {
            livello: 0,
            freccia: Some(true),
            icona: Icona::Progetto,
            testo: &nome,
            grassetto: true,
            attiva: false,
            coda: None,
            segno: None,
            suggerimento: if inglese() {
                format!("Engine: {}", t_dinamico(&quadro.nome_motore))
            } else {
                format!("Motore: {}", quadro.nome_motore)
            },
        })
        .clicked()
        {
            azioni.push(Azione::Scegli(Selezione::Mappa));
        }

        if quadro.progetto.domini.is_empty() {
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.add_space(12.0);
                ui.label(RichText::new(t("Ancora nessuna pagina. Scrivi nella chat, oppure usa il + qui sopra.")).color(tema.tenue).size(12.5));
            });
        }

        for dominio in &quadro.progetto.domini {
            let pagine: Vec<_> = quadro.progetto.pagine.iter().filter(|p| &p.dominio == dominio).collect();
            let aperta = !sessione.chiusi.contains(dominio);
            if riga(ui, tema, Riga {
                livello: 1,
                freccia: Some(aperta),
                icona: Icona::Cartella { colore: colore_dominio(dominio), aperta },
                testo: dominio,
                grassetto: false,
                attiva: false,
                coda: Some(pagine.len().to_string()),
                segno: None,
                suggerimento: String::new(),
            })
            .clicked()
            {
                commuta = Some(dominio.clone());
            }
            if !aperta {
                continue;
            }
            for pagina in pagine {
                let diff_voce = quadro.diff.voce(&pagina.id);
                let stato = if pagina.documento {
                    Stato::Documento
                } else if let Some(d) = diff_voce {
                    match d.azione {
                        pagine_motore::snapshot::AzioneDiff::Aggiunta => Stato::Scritta,
                        _ => Stato::DaRivedere,
                    }
                } else {
                    Stato::Costruita
                };
                let segno = if pagina.documento {
                    None
                } else {
                    diff_voce.map(|d| match d.azione {
                        pagine_motore::snapshot::AzioneDiff::Aggiunta => ("+", tema.accento),
                        _ => ("•", tema.avviso),
                    })
                };
                let suggerimento = if pagina.documento {
                    t("Documento").to_string()
                } else if let Some(d) = diff_voce {
                    t_dinamico(d.azione.nome())
                } else {
                    t("Sincronizzata").to_string()
                };
                if riga(ui, tema, Riga {
                    livello: 2,
                    freccia: None,
                    icona: Icona::Pagina { dominio, stato },
                    testo: pagina.nome(),
                    grassetto: false,
                    attiva: aperta_ora.as_deref() == Some(pagina.id.as_str()),
                    coda: None,
                    segno,
                    suggerimento,
                })
                .clicked()
                {
                    azioni.push(Azione::Scegli(Selezione::Pagina(pagina.id.clone())));
                }
            }
        }

        if !quadro.progetto.relazioni.is_empty() {
            let chiave = "/relazioni".to_string();
            let aperta = !sessione.chiusi.contains(&chiave);
            if riga(ui, tema, Riga {
                livello: 1,
                freccia: Some(aperta),
                icona: Icona::Cartella { colore: tema.relazione, aperta },
                testo: t("relazioni"),
                grassetto: false,
                attiva: false,
                coda: Some(quadro.progetto.relazioni.len().to_string()),
                segno: None,
                suggerimento: String::new(),
            })
            .clicked()
            {
                commuta = Some(chiave);
            }
            if aperta {
                for relazione in &quadro.progetto.relazioni {
                    let suggerimento = if relazione.domini.len() == 2 && inglese() {
                        format!("Links {} and {}", relazione.domini[0], relazione.domini[1])
                    } else if relazione.domini.len() == 2 {
                        format!("Collega {} e {}", relazione.domini[0], relazione.domini[1])
                    } else {
                        t("Il nome deve essere dominio-dominio").to_string()
                    };
                    if riga(ui, tema, Riga {
                        livello: 2,
                        freccia: None,
                        icona: Icona::Relazione,
                        testo: relazione.nome(),
                        grassetto: false,
                        attiva: aperta_ora.as_deref() == Some(relazione.id.as_str()),
                        coda: None,
                        segno: None,
                        suggerimento,
                    })
                    .clicked()
                    {
                        azioni.push(Azione::Scegli(Selezione::Pagina(relazione.id.clone())));
                    }
                }
            }
        }
    });

    if let Some(chiave) = commuta {
        if !sessione.chiusi.remove(&chiave) {
            sessione.chiusi.insert(chiave);
        }
    }
}

/// La legenda degli stati, in fondo all'albero.
pub fn legenda(ui: &mut Ui, tema: &Tema) {
    // Due righe da due voci: così nessuna va a capo a metà.
    for coppia in Stato::TUTTI.chunks(2) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(4.0, 2.0);
            ui.add_space(6.0);
            for stato in coppia {
                let (rect, _) = ui.allocate_exact_size(egui::vec2(8.0, 12.0), Sense::hover());
                ui.painter().circle_filled(rect.center(), 3.5, tema.colore_stato(*stato));
                ui.label(RichText::new(nome_stato(*stato)).color(tema.tenue).size(11.0));
                ui.add_space(10.0);
            }
        });
    }
}

// ---------------------------------------------------------------- albero contestuale: Asset 3D & Animazioni

/// Alberatura degli Asset 3D (modelli) e delle animazioni Kimodo (raggruppate per modello target).
pub fn albero_asset(ui: &mut Ui, tema: &Tema, sessione: &mut Sessione, azioni: &mut Vec<Azione>) {
    ui.horizontal(|ui| {
        ui.add_space(10.0);
        ui.label(RichText::new(t("Asset 3D")).strong().size(13.0));
    });
    ui.separator();

    let modelli: Vec<_> = sessione.quadro.catalogo_asset.modelli().into_iter().cloned().collect();
    let animazioni: Vec<_> = sessione.quadro.catalogo_asset.animazioni().into_iter().cloned().collect();
    let anteprima_id = sessione.anteprima.as_ref().map(|a| a.id_asset.clone());
    let mut commuta: Option<String> = None;

    egui::ScrollArea::vertical().id_salt("albero-asset-scroll").auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;

        // 1. Cartella Modelli 3D
        let chiave_mod = "asset:/modelli".to_string();
        let mod_aperta = !sessione.chiusi.contains(&chiave_mod);
        if riga(ui, tema, Riga {
            livello: 0,
            freccia: Some(mod_aperta),
            icona: Icona::Cartella { colore: tema.accento, aperta: mod_aperta },
            testo: t("Modelli 3D"),
            grassetto: true,
            attiva: false,
            coda: Some(modelli.len().to_string()),
            segno: None,
            suggerimento: "content/models/".to_string(),
        })
        .clicked()
        {
            commuta = Some(chiave_mod);
        }
        if mod_aperta {
            if modelli.is_empty() {
                ui.horizontal(|ui| {
                    ui.add_space(28.0);
                    ui.label(RichText::new(t("Nessun modello 3D.")).color(tema.tenue).size(12.0));
                });
            }
            for m in &modelli {
                let selezionato = sessione.asset_selezionati.contains(&m.id);
                let attivo = sessione.bozza_kimodo.modello_asset == m.id;
                let resp = riga(ui, tema, Riga {
                    livello: 1,
                    freccia: None,
                    icona: Icona::Bollino { lettera: "M", colore: tema.accento, quadrato: true },
                    testo: &m.id,
                    grassetto: attivo,
                    attiva: selezionato,
                    coda: None,
                    segno: selezionato.then_some(("✓", tema.accento)),
                    suggerimento: format!("{}\n{}", m.percorso, m.info_3d),
                });
                if resp.clicked() {
                    if !sessione.asset_selezionati.remove(&m.id) {
                        sessione.asset_selezionati.insert(m.id.clone());
                    }
                    sessione.bozza_kimodo.modello_asset = m.id.clone();
                    if let Some(p) = &m.pagina {
                        sessione.bozza_kimodo.pagina = p.clone();
                    }
                }
            }
        }

        // 2. Cartella Animazioni Kimodo (raggruppate per modello target)
        let chiave_anim = "asset:/animazioni".to_string();
        let anim_aperta = !sessione.chiusi.contains(&chiave_anim);
        if riga(ui, tema, Riga {
            livello: 0,
            freccia: Some(anim_aperta),
            icona: Icona::Cartella { colore: tema.bene, aperta: anim_aperta },
            testo: t("Animazioni Kimodo"),
            grassetto: true,
            attiva: false,
            coda: Some(animazioni.len().to_string()),
            segno: None,
            suggerimento: "content/animations/".to_string(),
        })
        .clicked()
        {
            commuta = Some(chiave_anim);
        }
        if anim_aperta {
            if animazioni.is_empty() {
                ui.horizontal(|ui| {
                    ui.add_space(28.0);
                    ui.label(RichText::new(t("Nessuna animazione.")).color(tema.tenue).size(12.0));
                });
            } else {
                let mut gruppi: BTreeMap<String, Vec<_>> = BTreeMap::new();
                for a in &animazioni {
                    let target = a
                        .kimodo
                        .as_ref()
                        .and_then(|k| k.modello_asset.clone())
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| t("generali").to_string());
                    gruppi.entry(target).or_default().push(a);
                }
                for (gruppo, lista) in gruppi {
                    let chiave_g = format!("asset:/anim/{gruppo}");
                    let g_aperta = !sessione.chiusi.contains(&chiave_g);
                    if riga(ui, tema, Riga {
                        livello: 1,
                        freccia: Some(g_aperta),
                        icona: Icona::Cartella { colore: colore_dominio(&gruppo), aperta: g_aperta },
                        testo: &gruppo,
                        grassetto: false,
                        attiva: false,
                        coda: Some(lista.len().to_string()),
                        segno: None,
                        suggerimento: String::new(),
                    })
                    .clicked()
                    {
                        commuta = Some(chiave_g);
                    }
                    if !g_aperta {
                        continue;
                    }
                    for a in lista {
                        let in_preview = anteprima_id.as_deref() == Some(a.id.as_str());
                        let selezionata = sessione.asset_selezionati.contains(&a.id);
                        let durata = a.kimodo.as_ref().map(|k| format!("{:.1}s", k.durata_secondi));
                        let segno = if in_preview {
                            Some(("▶", tema.bene))
                        } else if selezionata {
                            Some(("✓", tema.accento))
                        } else {
                            None
                        };
                        let resp = riga(ui, tema, Riga {
                            livello: 2,
                            freccia: None,
                            icona: Icona::Bollino { lettera: "A", colore: tema.bene, quadrato: false },
                            testo: &a.id,
                            grassetto: in_preview,
                            attiva: in_preview || selezionata,
                            coda: durata,
                            segno,
                            suggerimento: t("Clic per aprire la Preview 3D (clic destro per selezionare)").to_string(),
                        });
                        if resp.clicked() {
                            azioni.push(Azione::AnteprimaAnimazione(a.id.clone()));
                        } else if resp.secondary_clicked() {
                            if !sessione.asset_selezionati.remove(&a.id) {
                                sessione.asset_selezionati.insert(a.id.clone());
                            }
                        }
                    }
                }
            }
        }

        // 3. Coda Kimodo attiva (se presente)
        if sessione.kimodo_attivo.is_some() || !sessione.coda_kimodo.is_empty() {
            let chiave_coda = "asset:/coda".to_string();
            let coda_aperta = !sessione.chiusi.contains(&chiave_coda);
            let n = sessione.coda_kimodo.len() + usize::from(sessione.kimodo_attivo.is_some());
            if riga(ui, tema, Riga {
                livello: 0,
                freccia: Some(coda_aperta),
                icona: Icona::Cartella { colore: tema.avviso, aperta: coda_aperta },
                testo: t("Coda Kimodo"),
                grassetto: true,
                attiva: false,
                coda: Some(n.to_string()),
                segno: None,
                suggerimento: String::new(),
            })
            .clicked()
            {
                commuta = Some(chiave_coda);
            }
            if coda_aperta {
                if let Some(att) = &sessione.kimodo_attivo {
                    riga(ui, tema, Riga {
                        livello: 1,
                        freccia: None,
                        icona: Icona::Bollino { lettera: "…", colore: tema.avviso, quadrato: false },
                        testo: &att.nome,
                        grassetto: true,
                        attiva: false,
                        coda: Some(format!("{:.1}s", att.durata_secondi)),
                        segno: None,
                        suggerimento: att.prompt.clone(),
                    });
                }
                for q in &sessione.coda_kimodo {
                    riga(ui, tema, Riga {
                        livello: 1,
                        freccia: None,
                        icona: Icona::Bollino { lettera: "·", colore: tema.tenue, quadrato: false },
                        testo: &q.nome,
                        grassetto: false,
                        attiva: false,
                        coda: Some(format!("{:.1}s", q.durata_secondi)),
                        segno: None,
                        suggerimento: q.prompt.clone(),
                    });
                }
            }
        }
    });

    if let Some(chiave) = commuta {
        if !sessione.chiusi.remove(&chiave) {
            sessione.chiusi.insert(chiave);
        }
    }
}

pub fn legenda_asset(ui: &mut Ui, tema: &Tema) {
    ui.horizontal_wrapped(|ui| {
        ui.add_space(6.0);
        for (lettera, nome, colore, quadrato) in [
            ("M", t("Modello 3D"), tema.accento, true),
            ("A", t("Animazione"), tema.bene, false),
        ] {
            let (zona, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), Sense::hover());
            icone::bollino(ui.painter(), zona, colore, lettera, quadrato, None, tema.pannello);
            ui.label(RichText::new(nome).color(tema.tenue).size(11.0));
            ui.add_space(8.0);
        }
    });
}

// ---------------------------------------------------------------- albero contestuale: Codice / Build

#[derive(Default)]
struct NodoCodice<'a> {
    cartelle: BTreeMap<String, NodoCodice<'a>>,
    file: Vec<&'a FileBuild>,
}

impl<'a> NodoCodice<'a> {
    fn inserisci(&mut self, parti: &[&str], file: &'a FileBuild) {
        match parti {
            [] => {}
            [_solo] => self.file.push(file),
            [dir, resto @ ..] => {
                self.cartelle.entry((*dir).to_string()).or_default().inserisci(resto, file);
            }
        }
    }

    fn conta_file(&self) -> usize {
        self.file.len() + self.cartelle.values().map(NodoCodice::conta_file).sum::<usize>()
    }
}

fn aspetto_file_codice(tema: &Tema, f: &FileBuild) -> (&'static str, Color32, String) {
    match &f.origine {
        Origine::Pagina(id) => ("C", colore_dominio(id.split('/').next().unwrap_or("")), id.clone()),
        Origine::Controllo(id) => (
            "T",
            tema.bene,
            if inglese() { format!("checks for {id}") } else { format!("controlli di {id}") },
        ),
        Origine::Motore => ("M", tema.tenue, t("motore delle pagine").to_string()),
        Origine::Altro => {
            let ext = f.percorso.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
            match ext.as_str() {
                "rs" => ("R", Color32::from_rgb(235, 138, 86), String::new()),
                "ron" | "toml" | "json" => ("J", Color32::from_rgb(132, 186, 240), String::new()),
                "glb" | "gltf" | "bvh" | "fbx" => ("3", tema.bene, String::new()),
                _ => ("·", tema.tenue, String::new()),
            }
        }
    }
}

fn peso_breve(byte: u64) -> String {
    if byte < 1024 {
        format!("{byte}B")
    } else if byte < 1024 * 1024 {
        format!("{:.0}k", byte as f64 / 1024.0)
    } else {
        format!("{:.1}M", byte as f64 / (1024.0 * 1024.0))
    }
}

fn disegna_nodo_codice(
    ui: &mut Ui,
    tema: &Tema,
    nodo: &NodoCodice<'_>,
    prefisso: &str,
    livello: usize,
    chiusi: &std::collections::BTreeSet<String>,
    aperto: Option<&str>,
    commuta: &mut Option<String>,
    azioni: &mut Vec<Azione>,
) {
    for (nome_dir, figlio) in &nodo.cartelle {
        let percorso_dir = if prefisso.is_empty() { nome_dir.clone() } else { format!("{prefisso}/{nome_dir}") };
        let chiave = format!("codice:{percorso_dir}");
        let aperta = !chiusi.contains(&chiave);
        if riga(ui, tema, Riga {
            livello,
            freccia: Some(aperta),
            icona: Icona::Cartella { colore: colore_dominio(nome_dir), aperta },
            testo: nome_dir,
            grassetto: false,
            attiva: false,
            coda: Some(figlio.conta_file().to_string()),
            segno: None,
            suggerimento: percorso_dir.clone(),
        })
        .clicked()
        {
            *commuta = Some(chiave);
        }
        if aperta {
            disegna_nodo_codice(ui, tema, figlio, &percorso_dir, livello + 1, chiusi, aperto, commuta, azioni);
        }
    }

    for f in &nodo.file {
        let nome = f.percorso.rsplit('/').next().unwrap_or(&f.percorso);
        let (lettera, colore, sug) = aspetto_file_codice(tema, f);
        let attivo = aperto == Some(f.percorso.as_str());
        if riga(ui, tema, Riga {
            livello,
            freccia: None,
            icona: Icona::Bollino { lettera, colore, quadrato: true },
            testo: nome,
            grassetto: attivo,
            attiva: attivo,
            coda: Some(peso_breve(f.dimensione)),
            segno: None,
            suggerimento: if sug.is_empty() { f.percorso.clone() } else { format!("{}\n{sug}", f.percorso) },
        })
        .clicked()
        {
            azioni.push(Azione::ApriFileBuild(f.percorso.clone()));
        }
    }
}

/// Alberatura gerarchica a cartelle del codice sorgente del progetto (mostrata quando si apre Build/Codice).
pub fn albero_codice(ui: &mut Ui, tema: &Tema, sessione: &mut Sessione, azioni: &mut Vec<Azione>) {
    let struttura = &sessione.quadro.struttura;
    ui.horizontal(|ui| {
        ui.add_space(10.0);
        ui.label(RichText::new(t("Codice")).strong().size(13.0));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(8.0);
            ui.label(RichText::new(struttura.file.len().to_string()).color(tema.tenue).size(11.5));
        });
    });
    ui.separator();

    if !struttura.esiste || struttura.file.is_empty() {
        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            ui.add_space(10.0);
            ui.label(RichText::new(t("Non c'è ancora codice.")).color(tema.tenue).size(12.5));
        });
        return;
    }

    let mut radice = NodoCodice::default();
    for f in &struttura.file {
        let parti: Vec<&str> = f.percorso.split('/').collect();
        radice.inserisci(&parti, f);
    }

    let aperto = sessione.file_build.as_ref().map(|(p, _)| p.clone());
    let mut commuta: Option<String> = None;

    egui::ScrollArea::vertical().id_salt("albero-codice-scroll").auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        disegna_nodo_codice(ui, tema, &radice, "", 0, &sessione.chiusi, aperto.as_deref(), &mut commuta, azioni);
    });

    if let Some(chiave) = commuta {
        if !sessione.chiusi.remove(&chiave) {
            sessione.chiusi.insert(chiave);
        }
    }
}

pub fn legenda_codice(ui: &mut Ui, tema: &Tema) {
    ui.horizontal_wrapped(|ui| {
        ui.add_space(6.0);
        for (lettera, nome, colore) in [
            ("R", "Rust", Color32::from_rgb(235, 138, 86)),
            ("J", "Config", Color32::from_rgb(132, 186, 240)),
            ("3", "3D", tema.bene),
        ] {
            let (zona, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), Sense::hover());
            icone::bollino(ui.painter(), zona, colore, lettera, true, None, tema.pannello);
            ui.label(RichText::new(nome).color(tema.tenue).size(11.0));
            ui.add_space(6.0);
        }
    });
}
