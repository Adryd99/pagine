//! La mappa del progetto (domini come riquadri, relazioni come linee)
//! e la vista con tutti i cursori insieme.

use eframe::egui::{self, Align2, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui};

use pagine_motore::blocco::Stato;

use crate::icone::{self, LATO};
use crate::lingua::{inglese, nome_stato, plurale, t};
use crate::pagina::cursore;
use crate::pezzi::{scheda, tenue, Azione};
use crate::stato::{Selezione, Sessione};
use crate::tema::{colore_dominio, tenue_di, Tema};

const LARGO: f32 = 196.0;
const RIGA: f32 = 24.0;
const PAGINE_VISIBILI: usize = 5;

fn altezza_riquadro(pagine: usize) -> f32 {
    46.0 + RIGA * pagine.clamp(1, PAGINE_VISIBILI) as f32 + if pagine > PAGINE_VISIBILI { 20.0 } else { 6.0 }
}

pub fn mappa(ui: &mut Ui, tema: &Tema, sessione: &Sessione, azioni: &mut Vec<Azione>) {
    let quadro = &sessione.quadro;
    ui.add_space(18.0);
    ui.horizontal(|ui| {
        ui.add_space(28.0);
        ui.vertical(|ui| {
            ui.label(RichText::new(t("Mappa del progetto")).size(20.0).strong());
            let coda = if !quadro.da_costruire.is_empty() {
                let quante = quadro.da_costruire.len();
                if inglese() {
                    format!(" {quante} {} to build.", plurale(quante, "page", "pages"))
                } else {
                    format!(" {quante} pagine da costruire.")
                }
            } else if !quadro.progetto.pagine.is_empty() {
                t(" Tutto è aggiornato.").to_string()
            } else {
                String::new()
            };
            let (domini, pagine, relazioni) = (quadro.progetto.domini.len(), quadro.progetto.pagine.len(), quadro.progetto.relazioni.len());
            let conto = if inglese() {
                format!(
                    "{domini} {}, {pagine} {}, {relazioni} {}.{coda}",
                    plurale(domini, "domain", "domains"),
                    plurale(pagine, "page", "pages"),
                    plurale(relazioni, "relation", "relations")
                )
            } else {
                format!("{domini} domini, {pagine} pagine, {relazioni} relazioni.{coda}")
            };
            tenue(ui, tema, conto);
        });
    });

    if quadro.progetto.domini.is_empty() {
        ui.add_space(40.0);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new(t("Il progetto è vuoto.")).size(16.0));
            tenue(ui, tema, t("Scrivi nella chat cosa vuoi costruire: le pagine nasceranno da lì."));
        });
        return;
    }

    let area = ui.available_rect_before_wrap().shrink2(egui::vec2(28.0, 16.0));
    ui.allocate_rect(area, Sense::hover());
    let p = ui.painter_at(area);

    // I domini stanno su un ovale: così ogni relazione è una linea dritta tra due riquadri.
    let domini = &quadro.progetto.domini;
    let n = domini.len();
    let raggio_x = (area.width() / 2.0 - LARGO / 2.0 - 8.0).max(0.0);
    let raggio_y = (area.height() / 2.0 - 90.0).max(0.0);
    let centri: Vec<Pos2> = (0..n)
        .map(|i| {
            if n == 1 {
                return area.center();
            }
            let angolo = std::f32::consts::TAU * i as f32 / n as f32 - std::f32::consts::FRAC_PI_2;
            area.center() + egui::vec2(raggio_x * angolo.cos(), raggio_y * angolo.sin())
        })
        .collect();
    let centro_di = |nome: &str| domini.iter().position(|d| d == nome).map(|i| centri[i]);

    // Prima le linee, sotto ai riquadri.
    let mut etichette = Vec::new();
    for relazione in &quadro.progetto.relazioni {
        if relazione.domini.len() != 2 {
            continue;
        }
        let (Some(a), Some(b)) = (centro_di(&relazione.domini[0]), centro_di(&relazione.domini[1])) else { continue };
        p.line_segment([a, b], Stroke::new(1.5, tenue_di(tema.relazione, 0.7)));
        etichette.push((relazione, a + (b - a) * 0.5));
    }

    // I riquadri dei domini.
    for (i, dominio) in domini.iter().enumerate() {
        let pagine: Vec<_> = quadro.progetto.pagine.iter().filter(|pg| &pg.dominio == dominio).collect();
        let colore = colore_dominio(dominio);
        let rect = Rect::from_center_size(centri[i], egui::vec2(LARGO, altezza_riquadro(pagine.len())));
        p.rect(rect, CornerRadius::same(10), tema.scheda, Stroke::new(1.0, tema.bordo), StrokeKind::Inside);
        let barra = Rect::from_min_max(rect.min, egui::pos2(rect.right(), rect.top() + 4.0));
        p.rect_filled(barra, CornerRadius { nw: 10, ne: 10, sw: 0, se: 0 }, colore);

        let y = rect.top() + 24.0;
        icone::cartella(&p, Rect::from_center_size(egui::pos2(rect.left() + 20.0, y), egui::vec2(LATO, LATO)), colore, true);
        p.text(egui::pos2(rect.left() + 34.0, y), Align2::LEFT_CENTER, dominio, FontId::proportional(15.0), tema.inchiostro);
        let quante = if inglese() {
            format!("{} {}", pagine.len(), plurale(pagine.len(), "page", "pages"))
        } else if pagine.len() == 1 {
            "1 pagina".to_string()
        } else {
            format!("{} pagine", pagine.len())
        };
        p.text(egui::pos2(rect.right() - 10.0, y), Align2::RIGHT_CENTER, quante, FontId::proportional(11.0), tema.tenue);

        for (j, pagina) in pagine.iter().take(PAGINE_VISIBILI).enumerate() {
            let riga = Rect::from_min_size(egui::pos2(rect.left() + 6.0, rect.top() + 40.0 + RIGA * j as f32), egui::vec2(LARGO - 12.0, RIGA));
            let risposta = ui.interact(riga, ui.scope_id().with(("mappa", &pagina.id)), Sense::click());
            let fondo = if risposta.hovered() {
                p.rect_filled(riga, CornerRadius::same(5), tema.velo);
                tema.scheda
            } else {
                tema.scheda
            };
            let stato = quadro.stato(&pagina.id);
            icone::bollino(
                &p,
                Rect::from_center_size(egui::pos2(riga.left() + 14.0, riga.center().y), egui::vec2(LATO, LATO)),
                colore,
                if stato == Stato::Documento { "D" } else { "P" },
                stato == Stato::Documento,
                (stato != Stato::Documento).then(|| tema.colore_stato(stato)),
                fondo,
            );
            p.with_clip_rect(riga).text(
                egui::pos2(riga.left() + 28.0, riga.center().y),
                Align2::LEFT_CENTER,
                pagina.nome(),
                FontId::proportional(13.0),
                tema.inchiostro,
            );
            if risposta.on_hover_text(nome_stato(stato)).clicked() {
                azioni.push(Azione::Scegli(Selezione::Pagina(pagina.id.clone())));
            }
        }
        if pagine.len() > PAGINE_VISIBILI {
            p.text(
                egui::pos2(rect.left() + 14.0, rect.bottom() - 14.0),
                Align2::LEFT_CENTER,
                if inglese() {
                    format!("and {} more", pagine.len() - PAGINE_VISIBILI)
                } else {
                    format!("e altre {}", pagine.len() - PAGINE_VISIBILI)
                },
                FontId::proportional(11.0),
                tema.tenue,
            );
        }
    }

    // Le etichette delle relazioni, sopra a tutto.
    for (relazione, centro) in etichette {
        let scritta = p.layout_no_wrap(relazione.nome().to_string(), FontId::proportional(11.5), tema.inchiostro);
        let rect = Rect::from_center_size(centro, egui::vec2(scritta.size().x + 38.0, 22.0));
        let risposta = ui.interact(rect, ui.scope_id().with(("relazione", &relazione.id)), Sense::click());
        let bordo = if risposta.hovered() { tema.relazione } else { tema.bordo };
        p.rect(rect, CornerRadius::same(11), tema.carta, Stroke::new(1.0, bordo), StrokeKind::Inside);
        icone::bollino(
            &p,
            Rect::from_center_size(egui::pos2(rect.left() + 13.0, rect.center().y), egui::vec2(14.0, 14.0)),
            tema.relazione,
            "R",
            true,
            None,
            tema.carta,
        );
        p.galley(egui::pos2(rect.left() + 26.0, rect.center().y - scritta.size().y / 2.0), scritta, tema.inchiostro);
        if risposta.on_hover_text(relazione.testo.clone()).clicked() {
            azioni.push(Azione::Scegli(Selezione::Pagina(relazione.id.clone())));
        }
    }
}

/// Tutti i cursori del progetto in un posto solo, per bilanciare.
pub fn valori(ui: &mut Ui, tema: &Tema, sessione: &mut Sessione, azioni: &mut Vec<Azione>) {
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.add_space(18.0);
        ui.horizontal_top(|ui| {
            ui.add_space(28.0);
            ui.vertical(|ui| {
                ui.set_width((ui.available_width() - 28.0).min(900.0));
                ui.label(RichText::new(t("Valori")).size(20.0).strong());
                tenue(ui, tema, t("Tutti i numeri del progetto. Cambiarli non ricostruisce nessuna pagina."));
                ui.add_space(10.0);

                if sessione.quadro.valori.is_empty() {
                    ui.add_space(30.0);
                    tenue(ui, tema, t("Ancora nessun cursore. Nascono da soli quando l'agente legge una pagina e ne scrive il riepilogo."));
                    return;
                }

                let esistenti: Vec<String> = sessione.quadro.progetto.pagine.iter().map(|p| p.id.clone()).collect();
                for (pagina, cursori) in sessione.quadro.valori.iter_mut() {
                    scheda(ui, tema, |ui| {
                        if esistenti.contains(pagina) {
                            if ui.link(RichText::new(pagina).strong()).clicked() {
                                azioni.push(Azione::Scegli(Selezione::Pagina(pagina.clone())));
                            }
                        } else {
                            ui.label(RichText::new(pagina).strong());
                        }
                        ui.separator();
                        let quanti = cursori.len();
                        for (i, (nome, voce)) in cursori.iter_mut().enumerate() {
                            ui.push_id((pagina, nome), |ui| {
                                if let Some(valore) = cursore(ui, tema, voce) {
                                    azioni.push(Azione::Valore { pagina: pagina.clone(), chiave: nome.clone(), valore });
                                }
                            });
                            if i + 1 < quanti {
                                ui.separator();
                            }
                        }
                    });
                    ui.add_space(10.0);
                }
            });
        });
    });
}
