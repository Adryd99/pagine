//! Le icone dell'albero, disegnate dall'app nello stile di un IDE: una cartella colorata
//! per ogni dominio, un bollino con una lettera per ogni tipo di file,
//! e un puntino che dice lo stato.

use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind};

use crate::tema::tenue_di;

/// Il lato delle icone dell'albero.
pub const LATO: f32 = 16.0;

fn punto(r: Rect, x: f32, y: f32) -> Pos2 {
    // Le coordinate sono in sedicesimi del riquadro, come in un disegno 16×16.
    Pos2::new(r.left() + r.width() * x / 16.0, r.top() + r.height() * y / 16.0)
}

pub fn cartella(p: &Painter, r: Rect, colore: Color32, aperta: bool) {
    let punti = vec![
        punto(r, 1.5, 3.2),
        punto(r, 6.0, 3.2),
        punto(r, 7.6, 4.9),
        punto(r, 14.5, 4.9),
        punto(r, 14.5, 13.0),
        punto(r, 1.5, 13.0),
    ];
    let pieno = tenue_di(colore, if aperta { 0.28 } else { 0.5 });
    p.add(Shape::convex_polygon(punti, pieno, Stroke::new(1.0, colore)));
}

/// Il bollino di un file: lettera e colore dicono cos'è, il puntino dice a che punto è.
pub fn bollino(p: &Painter, r: Rect, colore: Color32, lettera: &str, quadrato: bool, stato: Option<Color32>, sfondo: Color32) {
    let pieno = tenue_di(colore, 0.22);
    if quadrato {
        let interno = r.shrink(r.width() * 0.09);
        p.rect(interno, CornerRadius::same(3), pieno, Stroke::new(1.0, colore), StrokeKind::Inside);
    } else {
        p.circle(r.center(), r.width() * 0.41, pieno, Stroke::new(1.0, colore));
    }
    p.text(
        r.center() + egui::vec2(0.0, r.height() * 0.02),
        Align2::CENTER_CENTER,
        lettera,
        FontId::proportional(r.height() * 0.6),
        colore,
    );
    if let Some(colore_stato) = stato {
        let centro = punto(r, 12.8, 12.8);
        p.circle(centro, r.width() * 0.2, colore_stato, Stroke::new(1.2, sfondo));
    }
}

pub fn progetto(p: &Painter, r: Rect, colore: Color32) {
    let corpo = Rect::from_min_max(punto(r, 1.5, 2.5), punto(r, 14.5, 13.5));
    p.rect(corpo, CornerRadius::same(2), tenue_di(colore, 0.2), Stroke::new(1.0, colore), StrokeKind::Inside);
    p.line_segment([punto(r, 1.5, 5.5), punto(r, 14.5, 5.5)], Stroke::new(1.0, colore));
    p.rect_filled(Rect::from_min_max(punto(r, 3.5, 7.8), punto(r, 7.0, 11.3)), CornerRadius::same(1), colore);
}

/// La freccia che apre e chiude un ramo dell'albero.
pub fn freccia(p: &Painter, r: Rect, aperta: bool, colore: Color32) {
    let tratto = Stroke::new(1.4, colore);
    let punti = if aperta {
        [punto(r, 4.0, 6.0), punto(r, 8.0, 10.0), punto(r, 12.0, 6.0)]
    } else {
        [punto(r, 6.0, 4.0), punto(r, 10.0, 8.0), punto(r, 6.0, 12.0)]
    };
    p.line_segment([punti[0], punti[1]], tratto);
    p.line_segment([punti[1], punti[2]], tratto);
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Strumento {
    Roadmap,
    Albero,
    Mappa,
    Valori,
    Asset3d,
    Casa,
    Codice,
    Ingranaggio,
    Sole,
    Luna,
    Esporta,
}

fn spezzata(p: &Painter, r: Rect, punti: &[(f32, f32)], tratto: Stroke) {
    for coppia in punti.windows(2) {
        p.line_segment([punto(r, coppia[0].0, coppia[0].1), punto(r, coppia[1].0, coppia[1].1)], tratto);
    }
}

/// Le icone della striscia laterale, come le finestre degli strumenti di un IDE.
pub fn strumento(p: &Painter, r: Rect, quale: Strumento, colore: Color32) {
    let t = Stroke::new(1.3, colore);
    match quale {
        Strumento::Roadmap => {
            // Una bandierina su tre tappe: indica percorso e avanzamento.
            spezzata(p, r, &[(3.5, 13.5), (3.5, 2.5), (12.5, 4.5), (12.5, 8.8), (3.5, 7.8)], t);
            p.circle(punto(r, 8.5, 12.2), r.width() * 0.08, colore, Stroke::NONE);
            p.circle(punto(r, 12.2, 12.2), r.width() * 0.08, colore, Stroke::NONE);
        }
        Strumento::Albero => {
            spezzata(p, r, &[(2.5, 3.5), (6.5, 3.5), (7.7, 4.9), (13.5, 4.9), (13.5, 12.5), (2.5, 12.5), (2.5, 3.5)], t);
        }
        Strumento::Mappa => {
            spezzata(p, r, &[(6.0, 2.5), (2.0, 4.0), (2.0, 13.5), (6.0, 12.0), (10.0, 13.5), (14.0, 12.0), (14.0, 2.5), (10.0, 4.0), (6.0, 2.5)], t);
            spezzata(p, r, &[(6.0, 2.5), (6.0, 12.0)], t);
            spezzata(p, r, &[(10.0, 4.0), (10.0, 13.5)], t);
        }
        Strumento::Valori => {
            spezzata(p, r, &[(2.5, 5.0), (13.5, 5.0)], t);
            spezzata(p, r, &[(2.5, 11.0), (13.5, 11.0)], t);
            p.circle(punto(r, 9.5, 5.0), r.width() * 0.11, colore, Stroke::NONE);
            p.circle(punto(r, 5.5, 11.0), r.width() * 0.11, colore, Stroke::NONE);
        }
        Strumento::Asset3d => {
            // Un cubo isometrico 3D per modelli e animazioni Kimodo.
            spezzata(p, r, &[(8.0, 2.0), (13.5, 5.0), (13.5, 11.0), (8.0, 14.0), (2.5, 11.0), (2.5, 5.0), (8.0, 2.0)], t);
            spezzata(p, r, &[(2.5, 5.0), (8.0, 8.0), (13.5, 5.0)], t);
            spezzata(p, r, &[(8.0, 8.0), (8.0, 14.0)], t);
        }
        Strumento::Esporta => {
            // Un foglio da cui esce una freccia verso l'alto.
            spezzata(p, r, &[(3.0, 9.0), (3.0, 13.5), (13.0, 13.5), (13.0, 9.0)], t);
            spezzata(p, r, &[(8.0, 10.5), (8.0, 2.5)], t);
            spezzata(p, r, &[(5.0, 5.5), (8.0, 2.5), (11.0, 5.5)], t);
        }
        Strumento::Casa => {
            spezzata(p, r, &[(2.0, 8.0), (8.0, 2.5), (14.0, 8.0)], t);
            spezzata(p, r, &[(3.8, 6.8), (3.8, 13.5), (12.2, 13.5), (12.2, 6.8)], t);
        }
        Strumento::Codice => {
            spezzata(p, r, &[(5.5, 4.5), (2.0, 8.0), (5.5, 11.5)], t);
            spezzata(p, r, &[(10.5, 4.5), (14.0, 8.0), (10.5, 11.5)], t);
            spezzata(p, r, &[(9.3, 3.0), (6.7, 13.0)], t);
        }
        Strumento::Ingranaggio => {
            p.circle_stroke(r.center(), r.width() * 0.3, t);
            p.circle_stroke(r.center(), r.width() * 0.11, t);
            let dente = Stroke::new(2.2, colore);
            for i in 0..6 {
                let angolo = i as f32 * std::f32::consts::TAU / 6.0 + 0.26;
                let direzione = egui::vec2(angolo.cos(), angolo.sin());
                p.line_segment([r.center() + direzione * r.width() * 0.3, r.center() + direzione * r.width() * 0.44], dente);
            }
        }
        Strumento::Sole => {
            p.circle_stroke(r.center(), r.width() * 0.18, t);
            for i in 0..8 {
                let angolo = i as f32 * std::f32::consts::TAU / 8.0;
                let direzione = egui::vec2(angolo.cos(), angolo.sin());
                p.line_segment([r.center() + direzione * r.width() * 0.3, r.center() + direzione * r.width() * 0.41], t);
            }
        }
        Strumento::Luna => {
            let centro = r.center();
            let raggio = r.width() * 0.34;
            let mut punti = Vec::new();
            for i in 0..=20 {
                let a = 0.9 + i as f32 * (std::f32::consts::TAU - 1.8) / 20.0;
                punti.push(centro + egui::vec2(a.cos(), a.sin()) * raggio);
            }
            let dentro = centro + egui::vec2(raggio * 0.75, -raggio * 0.05);
            for i in 0..=20 {
                let a = (std::f32::consts::TAU - 1.25) - i as f32 * (std::f32::consts::TAU - 2.5) / 20.0;
                punti.push(dentro + egui::vec2(a.cos(), a.sin()) * raggio * 0.82);
            }
            punti.push(punti[0]);
            for coppia in punti.windows(2) {
                p.line_segment([coppia[0], coppia[1]], t);
            }
        }
    }
}
