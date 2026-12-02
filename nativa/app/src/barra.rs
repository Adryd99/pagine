//! La barra della build: avvia, mostra a che punto è con una barra di avanzamento,
//! e alla fine dice com'è andata, pagina per pagina.

use std::collections::BTreeMap;
use std::time::Duration;

use eframe::egui::{self, RichText, Ui};
use pagine_motore::blocco::ID_INSIEME;
use pagine_motore::build::{EsitoBreve, EsitoPagina};

use crate::pezzi::{chip, pulsante_nudo, pulsante_pieno, punti, riquadro, tenue, Azione};
use crate::stato::{chiave_risposta_pagina, Avanzamento, FasePagina, Lavoro, Quadro, Selezione, Sessione};
use crate::tema::Tema;

/// Un tempo scritto come lo direbbe una persona: «8 s», «1 min 05 s».
fn durata(tempo: Duration) -> String {
    let secondi = tempo.as_secs();
    if secondi < 60 {
        format!("{secondi} s")
    } else {
        format!("{} min {:02} s", secondi / 60, secondi % 60)
    }
}

/// Il nome da mostrare: il lavoro finale del coordinatore non è una pagina.
fn nome(pagina: &str) -> &str {
    if pagina == ID_INSIEME {
        "il gioco intero (coordinatore)"
    } else {
        pagina
    }
}

/// La barra di avanzamento con i dettagli: quale pagina, quale passo, da quanto.
fn avanzamento(ui: &mut Ui, tema: &Tema, a: &Avanzamento) {
    let totali = a.pagine.len();
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        let conto = if a.coordinatore_da.is_some() {
            "Coordinatore".to_string()
        } else if totali == 0 {
            "Preparo la build…".to_string()
        } else {
            format!("Pagina {} di {totali}", (a.indice + 1).min(totali))
        };
        ui.label(RichText::new(conto).strong().size(12.5));
        if a.coordinatore_da.is_some() {
            tenue(ui, tema, "prima delle pagine");
        } else if let Some((pagina, _)) = a.pagine.get(a.indice) {
            ui.label(RichText::new(nome(pagina)).color(tema.accento).size(12.5));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(8.0);
            tenue(ui, tema, format!("in tutto {}", durata(a.inizio.elapsed())));
            // La stima compare dopo la prima pagina costruita: prima non c'è nulla su cui basarla.
            if let Some(manca) = a.stima_rimanente() {
                let minuti = manca.as_secs().div_ceil(60).max(1);
                ui.label(RichText::new(format!("mancano circa {minuti} min")).size(12.5))
                    .on_hover_text("Stima dalla durata media delle pagine già costruite in questa build.");
            }
        });
    });
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        ui.add(
            egui::ProgressBar::new(a.frazione())
                .desired_width(ui.available_width() - 8.0)
                .desired_height(10.0)
                .fill(tema.accento),
        );
    });
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        match a.passo {
            _ if a.coordinatore_da.is_some() => {
                ui.spinner();
                ui.label(RichText::new("Il coordinatore legge tutto il progetto e scrive la guida comune").size(12.5));
                if let Some(da) = a.coordinatore_da {
                    tenue(ui, tema, format!("da {}", durata(da.elapsed())));
                }
            }
            Some(passo) => {
                ui.spinner();
                ui.label(RichText::new(passo.descrizione(a.tentativo)).size(12.5));
                tenue(ui, tema, format!("da {}", durata(a.passo_da.elapsed())));
            }
            None if totali == 0 => {
                ui.spinner();
                tenue(ui, tema, "Controllo cosa è cambiato");
            }
            None => {
                tenue(ui, tema, "Passo alla pagina successiva");
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(8.0);
            tenue(ui, tema, format!("pagine finite: {} su {totali}", a.fatte()));
        });
    });
}

/// Le domande di una pagina, ognuna con la sua casella: si risponde senza aspettare la fine della build.
fn domande_in_build(
    ui: &mut Ui,
    tema: &Tema,
    pagina: &str,
    domande: &[String],
    risposte: &mut BTreeMap<String, String>,
    bloccata: bool,
    azioni: &mut Vec<Azione>,
) {
    riquadro(ui, tema.fondo_avviso, |ui| {
        let mut scritta = false;
        let mut invio = false;
        for (i, domanda) in domande.iter().enumerate() {
            ui.add(egui::Label::new(RichText::new(domanda).color(tema.avviso)).wrap());
            let testo = risposte.entry(chiave_risposta_pagina(pagina, i)).or_default();
            let campo = ui.add(egui::TextEdit::singleline(testo).hint_text("La tua risposta…").desired_width(f32::INFINITY));
            scritta |= !testo.trim().is_empty();
            invio |= campo.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        }
        ui.horizontal(|ui| {
            let pronto = scritta && !bloccata;
            if (pulsante_pieno(ui, tema, "Invia le risposte", pronto).clicked() || invio) && pronto {
                azioni.push(Azione::RispondiPagina(pagina.to_string()));
            }
            let nota = if bloccata {
                "Prima salva le modifiche al testo di questa pagina."
            } else {
                "La build riprende questa pagina da sola, dopo le altre."
            };
            ui.label(RichText::new(nota).color(tema.avviso).size(12.0));
        });
    });
}

/// L'elenco delle pagine della build in corso, ognuna con il suo stato.
/// Le pagine ferme per una domanda o una conferma si sbloccano da qui, mentre la build lavora.
fn elenco_in_corso(
    ui: &mut Ui,
    tema: &Tema,
    a: &Avanzamento,
    quadro: &Quadro,
    risposte: &mut BTreeMap<String, String>,
    non_salvata: Option<&str>,
    azioni: &mut Vec<Azione>,
) {
    for (posizione, (pagina, fase)) in a.pagine.iter().enumerate() {
        // Una pagina ripresa compare di nuovo più in basso: la voce vecchia resta solo come traccia.
        let ripresa = a.pagine.iter().skip(posizione + 1).any(|(altra, _)| altra == pagina);
        if ripresa {
            ui.horizontal(|ui| {
                chip(ui, "ripresa", tema.tenue);
                ui.label(RichText::new(pagina).size(12.5).color(tema.tenue));
            });
            continue;
        }
        let attuale = quadro.riepilogo_attuale(pagina);
        let bloccata = non_salvata == Some(pagina.as_str());
        match fase {
            FasePagina::Fatta(EsitoBreve::Domande) => {
                ui.horizontal(|ui| {
                    chip(ui, "domande", tema.avviso);
                    if ui.link(RichText::new(pagina).size(12.5).strong()).clicked() {
                        azioni.push(Azione::Scegli(Selezione::Pagina(pagina.clone())));
                    }
                });
                match attuale {
                    Some(r) if !r.domande.is_empty() => domande_in_build(ui, tema, pagina, &r.domande, risposte, bloccata, azioni),
                    _ => {
                        tenue(ui, tema, "    Risposta ricevuta: la riprendo appena finisco le altre.");
                    }
                }
                continue;
            }
            FasePagina::Fatta(EsitoBreve::DaConfermare) => {
                ui.horizontal(|ui| {
                    chip(ui, "da confermare", tema.accento);
                    if ui.link(RichText::new(pagina).size(12.5).strong()).clicked() {
                        azioni.push(Azione::Scegli(Selezione::Pagina(pagina.clone())));
                    }
                });
                match attuale {
                    Some(r) if !r.confermato => {
                        riquadro(ui, tema.incavo, |ui| {
                            tenue(ui, tema, "Ho capito che:");
                            punti(ui, tema, &r.punti);
                            ui.horizontal(|ui| {
                                if pulsante_pieno(ui, tema, "Conferma", true).clicked() {
                                    azioni.push(Azione::Conferma(pagina.clone()));
                                }
                                tenue(ui, tema, "La build riprende questa pagina da sola, dopo le altre.");
                            });
                        });
                    }
                    _ => {
                        tenue(ui, tema, "    Confermata: la riprendo appena finisco le altre.");
                    }
                }
                continue;
            }
            _ => {}
        }
        ui.horizontal(|ui| {
            match fase {
                FasePagina::InAttesa => chip(ui, "in attesa", tema.tenue),
                FasePagina::InCorso => chip(ui, "in corso", tema.accento),
                FasePagina::Fatta(EsitoBreve::Costruita) => chip(ui, "costruita", tema.bene),
                FasePagina::Fatta(EsitoBreve::DaConfermare) => chip(ui, "da confermare", tema.accento),
                FasePagina::Fatta(EsitoBreve::Domande) => chip(ui, "domande", tema.avviso),
                FasePagina::Fatta(EsitoBreve::Fallita) => chip(ui, "non riuscita", tema.errore),
            }
            let testo = RichText::new(nome(pagina)).size(12.5);
            ui.label(if *fase == FasePagina::InCorso { testo.strong() } else { testo });
        });
    }
}

pub fn barra(ui: &mut Ui, tema: &Tema, sessione: &mut Sessione, azioni: &mut Vec<Azione>) {
    let in_build = sessione.in_corso == Some(Lavoro::Build);
    let da_fare = sessione.quadro.da_costruire.len();
    let ha_esito =
        in_build || sessione.resoconto.is_some() || sessione.errore_build.is_some() || sessione.quadro.guida.is_some();

    ui.horizontal(|ui| {
        ui.add_space(8.0);
        let testo = if in_build {
            "Build in corso".to_string()
        } else if da_fare == 1 {
            "🔨 Costruisci 1 pagina".to_string()
        } else if da_fare > 0 {
            format!("🔨 Costruisci {da_fare} pagine")
        } else if sessione.quadro.insieme_da_fare {
            "🔨 Metti insieme il gioco".to_string()
        } else {
            "Tutto aggiornato".to_string()
        };
        let pronto = (da_fare > 0 || sessione.quadro.insieme_da_fare) && sessione.in_corso.is_none();
        if pulsante_pieno(ui, tema, &testo, pronto).clicked() {
            azioni.push(Azione::Build);
        }
        if in_build {
            if sessione.interruzione_richiesta() {
                ui.spinner();
                ui.label(RichText::new("Interrompo…").color(tema.avviso));
            } else if ui
                .add(egui::Button::new(RichText::new("Interrompi").color(tema.errore).strong()))
                .on_hover_text("Ferma la build. Le pagine già finite restano costruite; quella in corso viene tolta.")
                .clicked()
            {
                azioni.push(Azione::InterrompiBuild);
            }
        }
        ui.checkbox(&mut sessione.conferma_da_solo, RichText::new("conferma da solo i riepiloghi").color(tema.tenue))
            .on_hover_text("Se spento, la build aspetta che tu confermi ogni riepilogo.");

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(8.0);
            if ha_esito {
                let etichetta = match (in_build, sessione.build_aperta) {
                    (true, true) => "Nascondi i dettagli",
                    (true, false) => "Mostra i dettagli",
                    (false, true) => "Nascondi",
                    (false, false) => "Ultima build",
                };
                if pulsante_nudo(ui, tema, etichetta).clicked() {
                    sessione.build_aperta = !sessione.build_aperta;
                }
            }
        });
    });

    // La barra di avanzamento resta visibile per tutta la build, anche con i dettagli chiusi.
    if let Some(a) = &sessione.avanzamento {
        avanzamento(ui, tema, a);
    }

    if !(sessione.build_aperta && ha_esito) {
        return;
    }
    ui.separator();
    // Durante la build serve più spazio: qui si risponde alle domande.
    let alto = if in_build { 340.0 } else { 220.0 };
    egui::ScrollArea::vertical().max_height(alto).auto_shrink([false, true]).show(ui, |ui| {
        if let Some(a) = &sessione.avanzamento {
            let non_salvata = sessione.editor.as_ref().filter(|e| e.modificato()).map(|e| e.id.as_str());
            elenco_in_corso(ui, tema, a, &sessione.quadro, &mut sessione.risposte, non_salvata, azioni);
        }

        if let Some(errore) = &sessione.errore_build {
            riquadro(ui, tema.fondo_errore, |ui| {
                ui.add(egui::Label::new(RichText::new(errore).color(tema.errore)).wrap());
            });
        }

        if let Some(resoconto) = &sessione.resoconto {
            if resoconto.interrotta {
                riquadro(ui, tema.fondo_avviso, |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new("Build interrotta. Le pagine già finite restano costruite; quella in corso è stata tolta. Puoi riprendere quando vuoi.")
                                .color(tema.avviso),
                        )
                        .wrap(),
                    );
                });
            }
            for (da, a) in &resoconto.spostate {
                tenue(ui, tema, format!("Spostata: {da} → {a}. Niente da ricostruire."));
            }
            for id in &resoconto.rimosse {
                tenue(ui, tema, format!("Rimossa: {id}. Codice cancellato."));
            }
            if resoconto.pagine.is_empty() && resoconto.rimosse.is_empty() && resoconto.spostate.is_empty() && !resoconto.interrotta {
                tenue(ui, tema, "Niente da ricostruire.");
            }
            for voce in &resoconto.pagine {
                let (segno, colore, frase) = match &voce.esito {
                    EsitoPagina::Costruita { tentativi, controlli_eseguiti, .. } => {
                        let controlli = if *controlli_eseguiti { "controlli passati" } else { "controlli scritti ma non eseguiti" };
                        let quando = if *tentativi > 1 { format!(" al tentativo {tentativi}") } else { String::new() };
                        ("OK", tema.bene, format!("costruita, {controlli}{quando}"))
                    }
                    EsitoPagina::DaConfermare { .. } => ("ATTESA", tema.accento, "aspetta che tu confermi il riepilogo".to_string()),
                    EsitoPagina::Domande { .. } => ("DOMANDE", tema.avviso, "ha domande: apri la pagina e rispondi".to_string()),
                    EsitoPagina::Fallita { tentativi, .. } => (
                        "NO",
                        tema.errore,
                        format!("i controlli non passano dopo {tentativi} tentativi. Il codice è rimasto com'era"),
                    ),
                };
                ui.horizontal_wrapped(|ui| {
                    chip(ui, segno, colore);
                    if voce.id == ID_INSIEME {
                        ui.label(RichText::new(nome(&voce.id)).strong());
                    } else if ui.link(RichText::new(&voce.id).strong()).clicked() {
                        azioni.push(Azione::Scegli(Selezione::Pagina(voce.id.clone())));
                    }
                    tenue(ui, tema, frase);
                });
                for avviso in &voce.avvisi {
                    ui.label(RichText::new(format!("    Avviso: {avviso}")).color(tema.avviso).size(12.0));
                }
            }
        }

        if let Some((testo, attuale)) = &sessione.quadro.guida {
            let titolo = if *attuale { "Guida del coordinatore" } else { "Guida del coordinatore (da rifare alla prossima build)" };
            egui::CollapsingHeader::new(RichText::new(titolo).color(tema.tenue).size(12.0)).default_open(false).show(ui, |ui| {
                tenue(ui, tema, "Il coordinatore legge tutto il progetto, documenti compresi, e scrive questa guida. Ogni agente la riceve insieme alla sua pagina.");
                ui.add(egui::Label::new(RichText::new(testo).monospace().size(11.5)).wrap());
            });
        }

        if !sessione.righe_build.is_empty() {
            egui::CollapsingHeader::new(RichText::new("Passi della build").color(tema.tenue).size(12.0))
                .default_open(in_build)
                .show(ui, |ui| {
                    for riga in &sessione.righe_build {
                        ui.label(RichText::new(riga).monospace().size(11.5).color(tema.tenue));
                    }
                });
        }
    });
    ui.add_space(4.0);
}
