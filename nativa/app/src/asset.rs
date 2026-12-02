//! Vista Asset 3D & Animazioni (NVIDIA Kimodo su GPU AMD):
//! - Carica modelli 3D (`.glb`, `.gltf`, `.obj`, `.fbx`) dentro `content/models/` con ispezione automatica GLB.
//! - Genera animazioni 3D con NVIDIA Kimodo (Vulkan AMD `kimodo.cpp` o ROCm AMD) dentro `content/animations/`.
//! - Integra qualsiasi modello o animazione nel gioco con 1 click tramite la Chat AI.

use eframe::egui::{self, CornerRadius, Margin, RichText, Stroke, Ui};
use pagine_motore::asset::{VoceAsset, ESTENSIONI_MODELLI_3D};

use crate::lingua::{inglese, t};
use crate::pezzi::{chip, pulsante, pulsante_nudo, pulsante_pieno, riquadro, scheda, tenue, titolo_sezione, Azione};
use crate::stato::Sessione;
use crate::tema::Tema;

const LARGHEZZA_MASSIMA: f32 = 880.0;

fn formato_byte(b: u64) -> String {
    if b >= 1024 * 1024 {
        format!("{:.1} MB", b as f64 / (1024.0 * 1024.0))
    } else if b >= 1024 {
        format!("{:.0} KB", b as f64 / 1024.0)
    } else {
        format!("{b} B")
    }
}

fn etichetta_backend(valore: &str) -> &'static str {
    match valore {
        "rocm" => "ROCm AMD (Python)",
        "cpu" => "CPU",
        _ => "Vulkan AMD (kimodo.cpp)",
    }
}

fn scheda_asset(
    ui: &mut Ui,
    tema: &Tema,
    voce: &VoceAsset,
    libero: bool,
    selezionato: &mut bool,
    azioni: &mut Vec<Azione>,
    su_riusa: Option<&mut bool>,
) {
    let bordo = if *selezionato { tema.accento } else { tema.bordo };
    egui::Frame::new()
        .fill(tema.incavo)
        .stroke(Stroke::new(1.0, bordo))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(selezionato, "");
                ui.label(RichText::new(&voce.id).strong().size(13.5));
                if !voce.info_3d.is_empty() {
                    chip(ui, &voce.info_3d, tema.accento);
                }
                if voce.dimensione > 0 {
                    tenue(ui, tema, formato_byte(voce.dimensione));
                }
                if let Some(p) = &voce.pagina {
                    chip(ui, p, tema.tenue);
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if pulsante_nudo(ui, tema, t("Elimina")).clicked() && libero {
                        azioni.push(Azione::EliminaAsset(voce.id.clone()));
                    }
                    if pulsante(ui, t("Integra in Chat →"), libero).clicked() {
                        azioni.push(Azione::IntegraAssetInChat(voce.id.clone()));
                    }
                    if voce.tipo == pagine_motore::asset::TipoAsset::Animazione
                        && pulsante(ui, t("▶ Anteprima 3D"), true).clicked()
                    {
                        azioni.push(Azione::AnteprimaAnimazione(voce.id.clone()));
                    }
                    if let Some(flag) = su_riusa {
                        let etichetta = if voce.kimodo.is_some() {
                            t("Modifica e rigenera")
                        } else {
                            t("Usa per Kimodo")
                        };
                        if pulsante_nudo(ui, tema, etichetta).clicked() {
                            *flag = true;
                        }
                    }
                });
            });

            tenue(ui, tema, voce.percorso.clone());
            if !voce.file_extra.is_empty() {
                tenue(
                    ui,
                    tema,
                    if inglese() {
                        format!("Extra files: {}", voce.file_extra.join(", "))
                    } else {
                        format!("File extra: {}", voce.file_extra.join(", "))
                    },
                );
            }
            if let Some(k) = &voce.kimodo {
                let mut riga = format!("Kimodo ({}) · {:.1}s · {} passi · seed {}", etichetta_backend(&k.backend), k.durata_secondi, k.passi, k.seme);
                if let Some(m) = &k.modello_asset {
                    riga.push_str(&format!(" · target: {m}"));
                }
                tenue(ui, tema, riga);
                ui.add(egui::Label::new(RichText::new(format!("«{}»", k.prompt)).italics().size(12.0)).wrap());
            }
            if !voce.note.trim().is_empty() {
                ui.add(egui::Label::new(RichText::new(&voce.note).color(tema.tenue).size(12.0)).wrap());
            }
        });
}

pub fn vista(ui: &mut Ui, tema: &Tema, sessione: &mut Sessione, azioni: &mut Vec<Azione>) {
    let libero = sessione.in_corso.is_none();
    let in_kimodo = sessione.kimodo_attivo.is_some();
    let pagine_ids: Vec<String> = sessione
        .quadro
        .progetto
        .pagine
        .iter()
        .filter(|p| !p.documento)
        .map(|p| p.id.clone())
        .collect();
    let modelli: Vec<VoceAsset> = sessione.quadro.catalogo_asset.modelli().into_iter().cloned().collect();
    let animazioni: Vec<VoceAsset> = sessione.quadro.catalogo_asset.animazioni().into_iter().cloned().collect();
    let stato_kimodo = sessione.quadro.stato_kimodo.clone();

    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        egui::Frame::new().inner_margin(Margin::symmetric(24, 18)).show(ui, |ui| {
            let larghezza = ui.available_width().min(LARGHEZZA_MASSIMA);
            ui.set_max_width(larghezza);

            // Intestazione
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(t("Asset 3D & Animazioni (Kimodo AMD)")).size(22.0).strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if pulsante(ui, t("Cartella Kimodo…"), libero).clicked() {
                        azioni.push(Azione::ConfiguraCartellaKimodo);
                    }
                });
            });
            ui.horizontal_wrapped(|ui| {
                if stato_kimodo.trovato {
                    chip(ui, t("Kimodo AMD pronto"), tema.bene);
                } else {
                    chip(ui, t("Kimodo non configurato"), tema.avviso);
                }
                tenue(ui, tema, &stato_kimodo.descrizione);
            });

            // Barra selezione multipla per mandare modelli + animazioni insieme nella Chatbox
            let totale_asset = modelli.len() + animazioni.len();
            if totale_asset > 0 {
                // Ripulisce eventuali ID eliminati
                sessione
                    .asset_selezionati
                    .retain(|id| modelli.iter().any(|m| &m.id == id) || animazioni.iter().any(|a| &a.id == id));
                let quanti_sel = sessione.asset_selezionati.len();
                ui.add_space(8.0);
                riquadro(ui, tema.incavo, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let etichetta = if quanti_sel == 0 {
                            t("Seleziona più modelli/animazioni da integrare insieme →").to_string()
                        } else if inglese() {
                            format!("Integrate {quanti_sel} selected in Chat →")
                        } else {
                            format!("Integra {quanti_sel} selezionati in Chat →")
                        };
                        if pulsante_pieno(ui, tema, &etichetta, libero && quanti_sel > 0).clicked() {
                            azioni.push(Azione::IntegraAssetSelezionati);
                        }
                        if pulsante_nudo(ui, tema, t("Seleziona tutti")).clicked() {
                            for m in &modelli {
                                sessione.asset_selezionati.insert(m.id.clone());
                            }
                            for a in &animazioni {
                                sessione.asset_selezionati.insert(a.id.clone());
                            }
                        }
                        if quanti_sel > 0 && pulsante_nudo(ui, tema, t("Deseleziona")).clicked() {
                            sessione.asset_selezionati.clear();
                        }
                    });
                });
            }
            ui.add_space(12.0);

            // Preview 3D interattiva dell'animazione selezionata (se aperta)
            let mut chiudi_anteprima = false;
            if let Some(ant) = sessione.anteprima.as_mut() {
                chiudi_anteprima = crate::anteprima::scheda_anteprima(ui, tema, ant);
                ui.add_space(12.0);
            }
            if chiudi_anteprima {
                sessione.anteprima = None;
            }

            // ---------------------------------------------------------------- Sezione 1: Modelli 3D
            scheda(ui, tema, |ui| {
                titolo_sezione(
                    ui,
                    tema,
                    t("Modelli 3D"),
                    t("Carica file .glb, .gltf, .obj o .fbx dentro content/models/ del progetto (puoi anche trascinarli nella finestra)."),
                );
                ui.add_space(8.0);

                ui.horizontal_wrapped(|ui| {
                    if pulsante(ui, t("Scegli file 3D (.glb / .gltf / .obj / .fbx)…"), libero).clicked() {
                        if let Some(file) = rfd::FileDialog::new()
                            .set_title(t("Scegli un modello 3D"))
                            .add_filter("Modelli 3D", &ESTENSIONI_MODELLI_3D)
                            .pick_file()
                        {
                            if sessione.bozza_modello.nome.trim().is_empty() {
                                if let Some(stem) = file.file_stem().and_then(|s| s.to_str()) {
                                    sessione.bozza_modello.nome = stem.to_string();
                                }
                            }
                            sessione.bozza_modello.file_origine = Some(file);
                        }
                    }
                    if let Some(f) = &sessione.bozza_modello.file_origine {
                        let nome_f = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        chip(ui, &nome_f, tema.accento);
                    }
                });

                ui.add_space(6.0);
                egui::Grid::new("grid-modello-3d").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                    ui.label(t("Nome asset"));
                    ui.add(
                        egui::TextEdit::singleline(&mut sessione.bozza_modello.nome)
                            .hint_text(t("es. giocatore_capitano"))
                            .desired_width(260.0),
                    );
                    ui.end_row();

                    ui.label(t("Pagina collegata"));
                    let pag_sel = if sessione.bozza_modello.pagina.is_empty() {
                        t("Nessuna").to_string()
                    } else {
                        sessione.bozza_modello.pagina.clone()
                    };
                    egui::ComboBox::from_id_salt("modello-pagina")
                        .width(260.0)
                        .selected_text(pag_sel)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut sessione.bozza_modello.pagina, String::new(), t("Nessuna"));
                            for p in &pagine_ids {
                                ui.selectable_value(&mut sessione.bozza_modello.pagina, p.clone(), p);
                            }
                        });
                    ui.end_row();

                    ui.label(t("Note (opzionale)"));
                    ui.add(
                        egui::TextEdit::singleline(&mut sessione.bozza_modello.note)
                            .hint_text(t("es. scala 1.0, scheletro SOMA, personaggio principale"))
                            .desired_width(420.0),
                    );
                    ui.end_row();
                });

                ui.add_space(8.0);
                let pronto_mod = libero && sessione.bozza_modello.file_origine.is_some();
                if pulsante_pieno(ui, tema, t("Importa modello 3D nel progetto"), pronto_mod).clicked() {
                    azioni.push(Azione::ImportaModello3d);
                }

                if !modelli.is_empty() {
                    ui.add_space(10.0);
                    ui.separator();
                    ui.add_space(6.0);
                    for m in &modelli {
                        let mut sel = sessione.asset_selezionati.contains(&m.id);
                        let mut usa_in_kimodo = false;
                        scheda_asset(ui, tema, m, libero, &mut sel, azioni, Some(&mut usa_in_kimodo));
                        if sel {
                            sessione.asset_selezionati.insert(m.id.clone());
                        } else {
                            sessione.asset_selezionati.remove(&m.id);
                        }
                        if usa_in_kimodo {
                            sessione.bozza_kimodo.modello_asset = m.id.clone();
                            if let Some(p) = &m.pagina {
                                sessione.bozza_kimodo.pagina = p.clone();
                            }
                        }
                        ui.add_space(4.0);
                    }
                }
            });

            ui.add_space(14.0);

            // ---------------------------------------------------------------- Sezione 2: Animazioni Kimodo (AMD)
            scheda(ui, tema, |ui| {
                titolo_sezione(
                    ui,
                    tema,
                    t("Genera animazione con NVIDIA Kimodo (AMD)"),
                    t("Genera movimenti 3D da testo sulla tua GPU AMD (Vulkan kimodo.cpp o ROCm) e salvali subito in content/animations/."),
                );
                ui.add_space(8.0);

                egui::Grid::new("grid-kimodo").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                    ui.label(t("Nome animazione"));
                    ui.add(
                        egui::TextEdit::singleline(&mut sessione.bozza_kimodo.nome)
                            .hint_text(t("es. tuffo_salvataggio"))
                            .desired_width(260.0),
                    );
                    ui.end_row();

                    ui.label(t("Backend AMD"));
                    egui::ComboBox::from_id_salt("kimodo-backend")
                        .width(260.0)
                        .selected_text(etichetta_backend(&sessione.bozza_kimodo.backend))
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut sessione.bozza_kimodo.backend, "vulkan".to_string(), "Vulkan AMD (kimodo.cpp)");
                            ui.selectable_value(&mut sessione.bozza_kimodo.backend, "rocm".to_string(), "ROCm AMD (Python)");
                            ui.selectable_value(&mut sessione.bozza_kimodo.backend, "cpu".to_string(), "CPU");
                        });
                    ui.end_row();

                    ui.label(t("Durata (secondi)"));
                    ui.add(egui::Slider::new(&mut sessione.bozza_kimodo.durata_secondi, 1.0..=12.0).step_by(0.5).fixed_decimals(1));
                    ui.end_row();

                    ui.label(t("Passi / Seme"));
                    ui.horizontal(|ui| {
                        ui.add(egui::Slider::new(&mut sessione.bozza_kimodo.passi, 10..=100));
                        ui.add_space(8.0);
                        ui.label("Seed:");
                        ui.add(egui::DragValue::new(&mut sessione.bozza_kimodo.seme).range(0..=999_999));
                        if pulsante_nudo(ui, tema, "🎲").on_hover_text(t("Seme casuale")).clicked() {
                            let s = std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .map(|d| (d.subsec_nanos() % 100_000) as i64)
                                .unwrap_or(42);
                            sessione.bozza_kimodo.seme = s;
                        }
                    });
                    ui.end_row();

                    ui.label(t("Modello 3D target"));
                    let mod_sel = if sessione.bozza_kimodo.modello_asset.is_empty() {
                        t("Nessuno (solo scheletro SOMA)").to_string()
                    } else {
                        sessione.bozza_kimodo.modello_asset.clone()
                    };
                    egui::ComboBox::from_id_salt("kimodo-modello")
                        .width(260.0)
                        .selected_text(mod_sel)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut sessione.bozza_kimodo.modello_asset,
                                String::new(),
                                t("Nessuno (solo scheletro SOMA)"),
                            );
                            for m in &modelli {
                                ui.selectable_value(&mut sessione.bozza_kimodo.modello_asset, m.id.clone(), &m.id);
                            }
                        });
                    ui.end_row();

                    ui.label(t("Pagina collegata"));
                    let pag_sel = if sessione.bozza_kimodo.pagina.is_empty() {
                        t("Nessuna").to_string()
                    } else {
                        sessione.bozza_kimodo.pagina.clone()
                    };
                    egui::ComboBox::from_id_salt("kimodo-pagina")
                        .width(260.0)
                        .selected_text(pag_sel)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut sessione.bozza_kimodo.pagina, String::new(), t("Nessuna"));
                            for p in &pagine_ids {
                                ui.selectable_value(&mut sessione.bozza_kimodo.pagina, p.clone(), p);
                            }
                        });
                    ui.end_row();
                });

                ui.add_space(6.0);
                ui.label(RichText::new(t("Prompt di movimento (in inglese per Kimodo)")).strong().size(12.5));
                ui.add(
                    egui::TextEdit::multiline(&mut sessione.bozza_kimodo.prompt)
                        .desired_width(f32::INFINITY)
                        .desired_rows(3)
                        .hint_text(t("es. A volleyball player jumps high and spikes the ball forcefully with the right hand")),
                );
                ui.add_space(4.0);
                ui.checkbox(&mut sessione.bozza_kimodo.esporta_fbx, t("Esporta anche .fbx (richiede Blender) oltre a .glb e .bvh"));

                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    let pronto_k = stato_kimodo.trovato
                        && !sessione.bozza_kimodo.nome.trim().is_empty()
                        && !sessione.bozza_kimodo.prompt.trim().is_empty();
                    let etichetta_btn = if in_kimodo {
                        t("+ Aggiungi alla coda Kimodo")
                    } else {
                        t("Genera animazione con Kimodo →")
                    };
                    if pulsante_pieno(ui, tema, etichetta_btn, pronto_k).clicked() {
                        azioni.push(Azione::GeneraKimodo);
                    }
                    tenue(
                        ui,
                        tema,
                        t("La coda gira in background sulla GPU AMD mentre puoi continuare a usare la Chat AI."),
                    );
                });

                // Coda live di generazione Kimodo (attiva + in attesa)
                if let Some(attiva) = sessione.kimodo_attivo.clone() {
                    ui.add_space(8.0);
                    riquadro(ui, tema.incavo, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.spinner();
                            let totale = sessione.kimodo_totali.max(1);
                            let numero = (sessione.kimodo_fatti + 1).min(totale);
                            chip(ui, &format!("{numero}/{totale}"), tema.accento);
                            ui.label(RichText::new(&attiva.nome).strong().size(13.0));
                            if let Some(inizio) = sessione.kimodo_inizio {
                                let sec = inizio.elapsed().as_secs();
                                tenue(ui, tema, format!("{:02}:{:02}", sec / 60, sec % 60));
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if sessione.kimodo_interruzione_richiesta() {
                                    ui.label(RichText::new(t("Interrompo…")).color(tema.avviso).size(12.0));
                                } else if ui
                                    .add(egui::Button::new(RichText::new(t("Interrompi coda")).color(tema.errore).size(12.0)).frame(false))
                                    .clicked()
                                {
                                    azioni.push(Azione::InterrompiKimodo);
                                }
                            });
                        });
                        if !sessione.kimodo_stato.is_empty() {
                            tenue(ui, tema, &sessione.kimodo_stato);
                        }
                        if !sessione.kimodo_log.is_empty() {
                            ui.add_space(3.0);
                            let inizio = sessione.kimodo_log.len().saturating_sub(6);
                            for riga in &sessione.kimodo_log[inizio..] {
                                ui.add(egui::Label::new(RichText::new(riga).color(tema.tenue).size(11.5)).wrap());
                            }
                        }
                        if !sessione.coda_kimodo.is_empty() {
                            ui.add_space(6.0);
                            ui.separator();
                            ui.add_space(4.0);
                            tenue(ui, tema, t("In coda (partono in automatico una dopo l'altra):"));
                            for (idx, voce_coda) in sessione.coda_kimodo.iter().enumerate() {
                                ui.horizontal(|ui| {
                                    chip(ui, t("in attesa"), tema.tenue);
                                    ui.label(RichText::new(&voce_coda.nome).strong().size(12.0));
                                    tenue(ui, tema, format!("{:.1}s", voce_coda.durata_secondi));
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if ui
                                            .add(egui::Button::new(RichText::new("×").color(tema.tenue)).frame(false))
                                            .clicked()
                                        {
                                            azioni.push(Azione::RimuoviDaCodaKimodo(idx));
                                        }
                                    });
                                });
                            }
                        }
                    });
                }

                // Batch rapido: incolla più animazioni insieme e mettile tutte in coda
                ui.add_space(10.0);
                egui::CollapsingHeader::new(RichText::new(t("Batch: accoda più animazioni insieme")).strong().size(12.5))
                    .default_open(false)
                    .show(ui, |ui| {
                        tenue(
                            ui,
                            tema,
                            t("Una riga per animazione nel formato: nome | durata_sec | prompt in inglese (usa Modello target, Pagina, Passi e Backend scelti sopra)."),
                        );
                        ui.add_space(4.0);
                        ui.add(
                            egui::TextEdit::multiline(&mut sessione.bozza_batch_kimodo)
                                .desired_width(f32::INFINITY)
                                .desired_rows(5)
                                .hint_text("idle | 3.0 | A volleyball player stands in an athletic ready stance...\ncorsa | 2.5 | An athletic person jogs forward quickly...\ntuffo | 2.5 | A volleyball player dives forward to dig a low ball..."),
                        );
                        ui.add_space(6.0);
                        let pronto_batch = stato_kimodo.trovato && !sessione.bozza_batch_kimodo.trim().is_empty();
                        if pulsante(ui, t("Accoda tutte le animazioni →"), pronto_batch).clicked() {
                            azioni.push(Azione::AccodaBatchKimodo);
                        }
                    });

                if !animazioni.is_empty() {
                    ui.add_space(10.0);
                    ui.separator();
                    ui.add_space(6.0);
                    for a in &animazioni {
                        let mut sel = sessione.asset_selezionati.contains(&a.id);
                        let mut rigenera = false;
                        scheda_asset(ui, tema, a, libero, &mut sel, azioni, Some(&mut rigenera));
                        if sel {
                            sessione.asset_selezionati.insert(a.id.clone());
                        } else {
                            sessione.asset_selezionati.remove(&a.id);
                        }
                        if rigenera {
                            sessione.bozza_kimodo.nome = a.id.clone();
                            sessione.bozza_kimodo.pagina = a.pagina.clone().unwrap_or_default();
                            sessione.bozza_kimodo.note = a.note.clone();
                            if let Some(k) = &a.kimodo {
                                sessione.bozza_kimodo.prompt = k.prompt.clone();
                                sessione.bozza_kimodo.durata_secondi = k.durata_secondi;
                                sessione.bozza_kimodo.passi = k.passi;
                                sessione.bozza_kimodo.seme = k.seme;
                                sessione.bozza_kimodo.backend = k.backend.clone();
                                sessione.bozza_kimodo.modello_asset = k.modello_asset.clone().unwrap_or_default();
                            }
                        }
                        ui.add_space(4.0);
                    }
                }
            });
        });
    });
}
