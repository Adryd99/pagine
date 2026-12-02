//! I colori dell'app: un tema scuro con la tavolozza di IntelliJ e un tema chiaro.
//! Tutta l'interfaccia prende i colori da qui.

use eframe::egui::{self, Color32, CornerRadius, Stroke};
use pagine_motore::blocco::Stato;

#[derive(Clone, Copy)]
pub struct Tema {
    pub scuro: bool,
    /// Il fondo della zona di lavoro.
    pub carta: Color32,
    /// Il fondo dell'albero, della striscia e della chat.
    pub pannello: Color32,
    /// Il fondo delle schede.
    pub scheda: Color32,
    /// Un fondo leggermente diverso, dentro le schede.
    pub incavo: Color32,
    pub bordo: Color32,
    pub inchiostro: Color32,
    pub tenue: Color32,
    pub accento: Color32,
    pub su_accento: Color32,
    pub selezione: Color32,
    pub velo: Color32,
    pub relazione: Color32,
    pub avviso: Color32,
    pub fondo_avviso: Color32,
    pub errore: Color32,
    pub fondo_errore: Color32,
    pub bene: Color32,
}

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

impl Tema {
    pub fn scuro() -> Self {
        Tema {
            scuro: true,
            carta: rgb(0x1e, 0x1f, 0x22),
            pannello: rgb(0x2b, 0x2d, 0x30),
            scheda: rgb(0x2b, 0x2d, 0x30),
            incavo: rgb(0x23, 0x25, 0x28),
            bordo: rgb(0x39, 0x3b, 0x40),
            inchiostro: rgb(0xdf, 0xe1, 0xe5),
            tenue: rgb(0x9d, 0xa0, 0xa8),
            accento: rgb(0x35, 0x74, 0xf0),
            su_accento: Color32::WHITE,
            selezione: rgb(0x2e, 0x43, 0x6e),
            velo: Color32::from_rgba_premultiplied(18, 18, 18, 18),
            relazione: rgb(0xb3, 0x7f, 0xeb),
            avviso: rgb(0xf0, 0xc6, 0x74),
            fondo_avviso: rgb(0x3d, 0x32, 0x23),
            errore: rgb(0xff, 0x9a, 0xa2),
            fondo_errore: rgb(0x45, 0x27, 0x2a),
            bene: rgb(0x73, 0xd4, 0xa3),
        }
    }

    pub fn chiaro() -> Self {
        Tema {
            scuro: false,
            carta: rgb(0xfa, 0xf9, 0xf6),
            pannello: rgb(0xf2, 0xf1, 0xed),
            scheda: Color32::WHITE,
            incavo: rgb(0xf5, 0xf4, 0xf0),
            bordo: rgb(0xe0, 0xdd, 0xd4),
            inchiostro: rgb(0x23, 0x21, 0x1c),
            tenue: rgb(0x7b, 0x76, 0x6a),
            accento: rgb(0x3d, 0x5a, 0xfe),
            su_accento: Color32::WHITE,
            selezione: rgb(0xd5, 0xe1, 0xff),
            velo: Color32::from_rgba_premultiplied(0, 0, 0, 14),
            relazione: rgb(0x93, 0x33, 0xea),
            avviso: rgb(0x92, 0x60, 0x0e),
            fondo_avviso: rgb(0xfd, 0xf3, 0xdc),
            errore: rgb(0xb4, 0x23, 0x18),
            fondo_errore: rgb(0xfd, 0xec, 0xea),
            bene: rgb(0x15, 0x80, 0x3d),
        }
    }

    pub fn di(scuro: bool) -> Self {
        if scuro {
            Self::scuro()
        } else {
            Self::chiaro()
        }
    }

    pub fn colore_stato(&self, stato: Stato) -> Color32 {
        match stato {
            Stato::Scritta => rgb(0x8a, 0x8d, 0x94),
            Stato::Costruita => rgb(0x54, 0x8a, 0xf7),
            Stato::Provata => rgb(0x3f, 0xb9, 0x77),
            Stato::DaRivedere => rgb(0xf5, 0x9e, 0x0b),
            Stato::Documento => rgb(0x8a, 0x8d, 0x94),
        }
    }

    /// Applica il tema a tutti i controlli di egui.
    pub fn applica(&self, ctx: &egui::Context) {
        let mut v = if self.scuro { egui::Visuals::dark() } else { egui::Visuals::light() };
        v.override_text_color = Some(self.inchiostro);
        v.panel_fill = self.carta;
        v.window_fill = self.scheda;
        v.window_stroke = Stroke::new(1.0, self.bordo);
        v.extreme_bg_color = self.incavo;
        v.text_edit_bg_color = Some(self.incavo);
        v.faint_bg_color = self.incavo;
        v.hyperlink_color = self.accento;
        v.selection.bg_fill = self.selezione;
        v.selection.stroke = Stroke::new(1.0, self.accento);
        v.window_corner_radius = CornerRadius::same(10);

        let raggio = CornerRadius::same(6);
        v.widgets.noninteractive.bg_fill = self.scheda;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, self.bordo);
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, self.inchiostro);
        v.widgets.noninteractive.corner_radius = raggio;

        v.widgets.inactive.bg_fill = self.incavo;
        v.widgets.inactive.weak_bg_fill = self.incavo;
        v.widgets.inactive.bg_stroke = Stroke::new(1.0, self.bordo);
        v.widgets.inactive.fg_stroke = Stroke::new(1.0, self.inchiostro);
        v.widgets.inactive.corner_radius = raggio;

        let sopra = if self.scuro { rgb(0x39, 0x3b, 0x40) } else { rgb(0xe9, 0xe7, 0xe0) };
        v.widgets.hovered.bg_fill = sopra;
        v.widgets.hovered.weak_bg_fill = sopra;
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, self.tenue);
        v.widgets.hovered.fg_stroke = Stroke::new(1.0, self.inchiostro);
        v.widgets.hovered.corner_radius = raggio;

        v.widgets.active.bg_fill = self.selezione;
        v.widgets.active.weak_bg_fill = self.selezione;
        v.widgets.active.bg_stroke = Stroke::new(1.0, self.accento);
        v.widgets.active.fg_stroke = Stroke::new(1.0, self.inchiostro);
        v.widgets.active.corner_radius = raggio;

        v.widgets.open = v.widgets.hovered;
        // egui tiene due stili, chiaro e scuro, e di suo segue il sistema: qui decide l'app.
        ctx.set_theme(if self.scuro { egui::Theme::Dark } else { egui::Theme::Light });
        ctx.set_visuals_of(egui::Theme::Dark, v.clone());
        ctx.set_visuals_of(egui::Theme::Light, v);

        ctx.all_styles_mut(|stile| {
            stile.spacing.item_spacing = egui::vec2(8.0, 6.0);
            stile.spacing.button_padding = egui::vec2(10.0, 5.0);
            stile.spacing.interact_size.y = 26.0;
        });
    }
}

/// Ogni dominio ha sempre lo stesso colore, in tutta l'interfaccia.
pub fn colore_dominio(nome: &str) -> Color32 {
    match nome {
        "armi" => rgb(0xe5, 0x48, 0x4d),
        "personaggi" => rgb(0x4b, 0x8d, 0xf8),
        "effetti" => rgb(0x9b, 0x6c, 0xf6),
        "nemici" => rgb(0xf9, 0x73, 0x16),
        "livelli" => rgb(0x10, 0xb9, 0x81),
        "combattimento" => rgb(0xdc, 0x26, 0x26),
        "interfaccia" => rgb(0x0e, 0xa5, 0xe9),
        "oggetti" => rgb(0xd9, 0x77, 0x06),
        "generale" => rgb(0x8a, 0x8d, 0x94),
        altro => {
            const TAVOLOZZA: [Color32; 8] = [
                rgb(0x4b, 0x8d, 0xf8),
                rgb(0xe5, 0x48, 0x4d),
                rgb(0x10, 0xb9, 0x81),
                rgb(0x9b, 0x6c, 0xf6),
                rgb(0xf9, 0x73, 0x16),
                rgb(0x0e, 0xa5, 0xe9),
                rgb(0xd9, 0x77, 0x06),
                rgb(0xdb, 0x27, 0x77),
            ];
            let somma = altro.bytes().fold(0usize, |s, b| (s * 31 + b as usize) % 9973);
            TAVOLOZZA[somma % TAVOLOZZA.len()]
        }
    }
}

/// Un colore reso più trasparente, per i fondi tenui.
pub fn tenue_di(colore: Color32, alfa: f32) -> Color32 {
    colore.gamma_multiply(alfa)
}
