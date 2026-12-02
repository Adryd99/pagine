//! Preview 3D interattiva e in tempo reale delle animazioni BVH generate con NVIDIA Kimodo.
//! Disegna lo scheletro 3D con prospettiva, ombra a terra, griglia e camera orbitante (drag + zoom).

use std::time::Instant;

use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, RichText, Sense, Stroke, Ui};
use pagine_motore::bvh::AnimazioneBvh;

use crate::lingua::t;
use crate::pezzi::{chip, pulsante_nudo, scheda, tenue};
use crate::tema::Tema;

pub struct AnteprimaAnimazione {
    pub id_asset: String,
    pub animazione: AnimazioneBvh,
    pub in_riproduzione: bool,
    pub velocita: f32,
    pub tempo: f32,
    pub ultimo_tick: Instant,
    pub yaw: f32,
    pub pitch: f32,
    pub distanza: f32,
    pub segui_radice: bool,
}

impl AnteprimaAnimazione {
    pub fn nuova(id_asset: String, animazione: AnimazioneBvh) -> Self {
        AnteprimaAnimazione {
            id_asset,
            animazione,
            in_riproduzione: true,
            velocita: 1.0,
            tempo: 0.0,
            ultimo_tick: Instant::now(),
            yaw: 0.52,
            pitch: 0.28,
            distanza: 3.4,
            segui_radice: true,
        }
    }

    pub fn avanza(&mut self) {
        let ora = Instant::now();
        let dt = ora.duration_since(self.ultimo_tick).as_secs_f32().min(0.1);
        self.ultimo_tick = ora;
        if self.in_riproduzione {
            let durata = self.animazione.durata_secondi().max(0.05);
            self.tempo = (self.tempo + dt * self.velocita) % durata;
        }
    }

    pub fn indice_corrente(&self) -> usize {
        let tot = self.animazione.num_fotogrammi().max(1);
        let ft = self.animazione.frame_time.max(1.0 / 120.0);
        ((self.tempo / ft).floor() as usize).min(tot - 1)
    }
}

struct Camera3d {
    pos: [f32; 3],
    right: [f32; 3],
    up: [f32; 3],
    forward: [f32; 3],
    centro: Pos2,
    focale: f32,
}

impl Camera3d {
    fn nuova(target: [f32; 3], yaw: f32, pitch: f32, distanza: f32, rect: Rect) -> Self {
        let (sy, cy) = yaw.sin_cos();
        let (sp, cp) = pitch.sin_cos();
        let pos = [
            target[0] + distanza * cp * sy,
            target[1] + distanza * sp,
            target[2] + distanza * cp * cy,
        ];
        let forward = norm([target[0] - pos[0], target[1] - pos[1], target[2] - pos[2]]);
        let right = norm(cross(forward, [0.0, 1.0, 0.0]));
        let up = cross(right, forward);
        Camera3d {
            pos,
            right,
            up,
            forward,
            centro: rect.center(),
            focale: rect.height() * 1.05,
        }
    }

    fn proietta(&self, p: [f32; 3]) -> Option<(Pos2, f32)> {
        let d = [p[0] - self.pos[0], p[1] - self.pos[1], p[2] - self.pos[2]];
        let cz = dot(d, self.forward);
        if cz <= 0.15 {
            return None;
        }
        let cx = dot(d, self.right);
        let cy = dot(d, self.up);
        let sx = self.centro.x + (cx / cz) * self.focale;
        let sy = self.centro.y - (cy / cz) * self.focale;
        Some((Pos2::new(sx, sy), cz))
    }
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn norm(v: [f32; 3]) -> [f32; 3] {
    let l = dot(v, v).sqrt().max(1e-6);
    [v[0] / l, v[1] / l, v[2] / l]
}

fn e_dettaglio_facciale(nome: &str) -> bool {
    matches!(nome, "Jaw" | "LeftEye" | "RightEye")
}

fn colore_osso(nome: &str) -> Color32 {
    if nome.contains("Left") {
        Color32::from_rgb(92, 182, 255)
    } else if nome.contains("Right") {
        Color32::from_rgb(255, 146, 94)
    } else {
        Color32::from_rgb(225, 240, 255)
    }
}

/// Disegna la scheda interattiva di anteprima 3D. Restituisce `true` se l'utente ha premuto Chiudi.
pub fn scheda_anteprima(ui: &mut Ui, tema: &Tema, ant: &mut AnteprimaAnimazione) -> bool {
    ant.avanza();
    let mut chiudi = false;

    scheda(ui, tema, |ui| {
        let tot_frame = ant.animazione.num_fotogrammi().max(1);
        let durata = ant.animazione.durata_secondi();
        let idx = ant.indice_corrente();

        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(t("Anteprima 3D")).strong().size(14.5));
            chip(ui, &ant.id_asset, tema.accento);
            tenue(
                ui,
                tema,
                format!("Frame {}/{} · {:.2}s / {:.2}s", idx + 1, tot_frame, ant.tempo, durata),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if pulsante_nudo(ui, tema, t("Chiudi")).clicked() {
                    chiudi = true;
                }
            });
        });
        ui.add_space(6.0);

        // Area 3D interattiva (trascina per ruotare, rotella per zoom, doppio clic per reset)
        let larghezza = ui.available_width();
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(larghezza, 310.0), Sense::click_and_drag());
        if resp.dragged() {
            let delta = resp.drag_delta();
            ant.yaw -= delta.x * 0.012;
            ant.pitch = (ant.pitch + delta.y * 0.010).clamp(-0.15, 1.35);
        }
        if resp.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll.abs() > 0.1 {
                ant.distanza = (ant.distanza * (1.0 - scroll * 0.002)).clamp(1.4, 8.0);
            }
        }
        if resp.double_clicked() {
            ant.yaw = 0.52;
            ant.pitch = 0.28;
            ant.distanza = 3.4;
        }

        let painter = ui.painter_at(rect);
        let sfondo = if tema.scuro {
            Color32::from_rgb(16, 19, 25)
        } else {
            Color32::from_rgb(28, 32, 40)
        };
        painter.rect_filled(rect, CornerRadius::same(10), sfondo);
        painter.rect_stroke(rect, CornerRadius::same(10), Stroke::new(1.0, tema.bordo), egui::StrokeKind::Inside);

        let posizioni = ant.animazione.posizioni_mondo(idx);
        let root = posizioni.first().copied().unwrap_or([0.0, 0.9, 0.0]);
        let target = if ant.segui_radice {
            [root[0], 0.92, root[2]]
        } else {
            [0.0, 0.92, 0.0]
        };
        let cam = Camera3d::nuova(target, ant.yaw, ant.pitch, ant.distanza, rect);

        // 1. Griglia a terra (Y = 0) ancorata a passi da 0.5m
        let base_x = if ant.segui_radice { (root[0] * 2.0).floor() * 0.5 } else { 0.0 };
        let base_z = if ant.segui_radice { (root[2] * 2.0).floor() * 0.5 } else { 0.0 };
        let raggio_griglia = 5; // +-2.5m
        for k in -raggio_griglia..=raggio_griglia {
            let off = k as f32 * 0.5;
            let e_asse = (base_x + off).abs() < 0.01;
            let col = if e_asse {
                Color32::from_rgba_unmultiplied(110, 145, 200, 90)
            } else {
                Color32::from_rgba_unmultiplied(95, 110, 130, 48)
            };
            let a = [base_x + off, 0.0, base_z - 2.5];
            let b = [base_x + off, 0.0, base_z + 2.5];
            if let (Some((pa, _)), Some((pb, _))) = (cam.proietta(a), cam.proietta(b)) {
                painter.line_segment([pa, pb], Stroke::new(1.0, col));
            }
            let e_asse_z = (base_z + off).abs() < 0.01;
            let col_z = if e_asse_z {
                Color32::from_rgba_unmultiplied(110, 145, 200, 90)
            } else {
                Color32::from_rgba_unmultiplied(95, 110, 130, 48)
            };
            let c = [base_x - 2.5, 0.0, base_z + off];
            let d = [base_x + 2.5, 0.0, base_z + off];
            if let (Some((pc, _)), Some((pd, _))) = (cam.proietta(c), cam.proietta(d)) {
                painter.line_segment([pc, pd], Stroke::new(1.0, col_z));
            }
        }

        // 2. Ombra proiettata sul pavimento (Y = 0)
        let col_ombra = Color32::from_rgba_unmultiplied(0, 0, 0, 110);
        for (i, g) in ant.animazione.giunti.iter().enumerate() {
            if e_dettaglio_facciale(&g.nome) {
                continue;
            }
            let Some(p) = g.padre else { continue };
            if e_dettaglio_facciale(&ant.animazione.giunti[p].nome) {
                continue;
            }
            let a = [posizioni[p][0], 0.002, posizioni[p][2]];
            let b = [posizioni[i][0], 0.002, posizioni[i][2]];
            if let (Some((pa, _)), Some((pb, _))) = (cam.proietta(a), cam.proietta(b)) {
                painter.line_segment([pa, pb], Stroke::new(3.0, col_ombra));
            }
        }

        // 3. Ossa ordinate per profondità (dal più lontano al più vicino)
        let mut segmenti: Vec<(f32, Pos2, Pos2, Color32, f32)> = Vec::new();
        for (i, g) in ant.animazione.giunti.iter().enumerate() {
            if e_dettaglio_facciale(&g.nome) {
                continue;
            }
            let Some(p) = g.padre else { continue };
            let nome_padre = &ant.animazione.giunti[p].nome;
            if e_dettaglio_facciale(nome_padre) {
                continue;
            }
            // Ignora piccoli end-site della testa/mani troppo corti
            if g.e_fine && (nome_padre == "Head" || nome_padre.contains("Thumb")) {
                continue;
            }
            if let (Some((pa, za)), Some((pb, zb))) = (cam.proietta(posizioni[p]), cam.proietta(posizioni[i])) {
                let z_media = (za + zb) * 0.5;
                let spessore = (11.0 / z_media.max(1.0)).clamp(2.0, 5.5);
                segmenti.push((z_media, pa, pb, colore_osso(&g.nome), spessore));
            }
        }
        segmenti.sort_by(|a, b| b.0.total_cmp(&a.0));

        for (_, pa, pb, col, spessore) in segmenti {
            painter.line_segment([pa, pb], Stroke::new(spessore, col));
        }

        // 4. Giunti e cerchio della testa
        for (i, g) in ant.animazione.giunti.iter().enumerate() {
            if g.e_fine || e_dettaglio_facciale(&g.nome) {
                continue;
            }
            if let Some((pt, z)) = cam.proietta(posizioni[i]) {
                if g.nome == "Head" {
                    let r = (24.0 / z.max(1.0)).clamp(5.0, 14.0);
                    painter.circle_filled(pt, r, Color32::from_rgba_unmultiplied(225, 240, 255, 55));
                    painter.circle_stroke(pt, r, Stroke::new(1.8, Color32::from_rgb(225, 240, 255)));
                } else {
                    let r = (6.5 / z.max(1.0)).clamp(1.8, 3.8);
                    painter.circle_filled(pt, r, Color32::WHITE);
                }
            }
        }

        // Legenda discreta in basso a sinistra nella viewport
        painter.text(
            Pos2::new(rect.left() + 10.0, rect.bottom() - 10.0),
            egui::Align2::LEFT_BOTTOM,
            t("Trascina per ruotare · Rotella zoom · Doppio clic reset · Blu = sinistra, Arancio = destra"),
            egui::FontId::proportional(11.0),
            Color32::from_rgba_unmultiplied(195, 205, 220, 185),
        );

        ui.add_space(6.0);

        // Controlli di riproduzione
        ui.horizontal_wrapped(|ui| {
            let label_play = if ant.in_riproduzione { t("⏸ Pausa") } else { t("▶ Play") };
            if crate::pezzi::pulsante(ui, label_play, true).clicked() {
                ant.in_riproduzione = !ant.in_riproduzione;
                ant.ultimo_tick = Instant::now();
            }

            let mut tempo_ui = ant.tempo;
            ui.spacing_mut().slider_width = (ui.available_width() - 250.0).max(110.0);
            if ui
                .add(egui::Slider::new(&mut tempo_ui, 0.0..=durata.max(0.05)).show_value(false))
                .changed()
            {
                ant.tempo = tempo_ui;
                ant.in_riproduzione = false;
            }

            for v in [0.25_f32, 0.5, 1.0] {
                let attiva = (ant.velocita - v).abs() < 0.01;
                let testo = if v == 1.0 { "1×".to_string() } else { format!("{v}×") };
                if ui.selectable_label(attiva, testo).clicked() {
                    ant.velocita = v;
                }
            }

            ui.checkbox(&mut ant.segui_radice, t("Segui"));
        });
    });

    chiudi
}
