//! Lettura di file BVH (Biovision Hierarchy) generati da NVIDIA Kimodo e cinematica diretta 3D
//! per la preview animata nativa dentro l'IDE, senza dipendenze esterne.

use std::fs;
use std::path::{Path, PathBuf};

use crate::asset::VoceAsset;
use crate::{Errore, Esito};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CanaleBvh {
    XPos,
    YPos,
    ZPos,
    XRot,
    YRot,
    ZRot,
}

#[derive(Debug, Clone)]
pub struct GiuntoBvh {
    pub nome: String,
    pub padre: Option<usize>,
    pub offset: [f32; 3],
    pub canali: Vec<CanaleBvh>,
    pub inizio_canali: usize,
    pub e_fine: bool,
}

#[derive(Debug, Clone)]
pub struct AnimazioneBvh {
    pub giunti: Vec<GiuntoBvh>,
    pub frame_time: f32,
    pub fotogrammi: Vec<Vec<f32>>,
    /// Fattore di scala per portare lo scheletro in metri (es. 0.01 per BVH in cm).
    pub scala: f32,
    /// Quota minima Y del primo fotogramma (già scalata), usata come riferimento pavimento.
    pub terra_y: f32,
}

impl AnimazioneBvh {
    pub fn durata_secondi(&self) -> f32 {
        if self.fotogrammi.is_empty() {
            0.0
        } else {
            self.fotogrammi.len() as f32 * self.frame_time.max(1.0 / 120.0)
        }
    }

    pub fn num_fotogrammi(&self) -> usize {
        self.fotogrammi.len()
    }

    /// Calcola le posizioni 3D nel mondo (in metri, Y verso l'alto) di ogni giunto al fotogramma indicato.
    pub fn posizioni_mondo(&self, indice: usize) -> Vec<[f32; 3]> {
        let mut out = vec![[0.0f32; 3]; self.giunti.len()];
        let Some(frame) = self.fotogrammi.get(indice).or_else(|| self.fotogrammi.first()) else {
            return out;
        };

        let mut rotazioni: Vec<[[f32; 3]; 3]> = vec![identita(); self.giunti.len()];

        for (i, g) in self.giunti.iter().enumerate() {
            let mut pos_locale = [g.offset[0] * self.scala, g.offset[1] * self.scala, g.offset[2] * self.scala];
            let mut rot_locale = identita();

            for (c_idx, canale) in g.canali.iter().enumerate() {
                let v = frame.get(g.inizio_canali + c_idx).copied().unwrap_or(0.0);
                match canale {
                    CanaleBvh::XPos => pos_locale[0] += v * self.scala,
                    CanaleBvh::YPos => pos_locale[1] += v * self.scala,
                    CanaleBvh::ZPos => pos_locale[2] += v * self.scala,
                    CanaleBvh::XRot => rot_locale = mul_mat(rot_locale, rot_x(v.to_radians())),
                    CanaleBvh::YRot => rot_locale = mul_mat(rot_locale, rot_y(v.to_radians())),
                    CanaleBvh::ZRot => rot_locale = mul_mat(rot_locale, rot_z(v.to_radians())),
                }
            }

            if let Some(p) = g.padre {
                let pos_p = out[p];
                let rot_p = rotazioni[p];
                let ruotato = mul_vec(rot_p, pos_locale);
                out[i] = [pos_p[0] + ruotato[0], pos_p[1] + ruotato[1], pos_p[2] + ruotato[2]];
                rotazioni[i] = mul_mat(rot_p, rot_locale);
            } else {
                out[i] = pos_locale;
                rotazioni[i] = rot_locale;
            }
        }

        // Porta il pavimento vicino a Y = 0
        for p in &mut out {
            p[1] -= self.terra_y;
        }
        out
    }
}

fn identita() -> [[f32; 3]; 3] {
    [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
}

fn rot_x(a: f32) -> [[f32; 3]; 3] {
    let (s, c) = a.sin_cos();
    [[1.0, 0.0, 0.0], [0.0, c, -s], [0.0, s, c]]
}

fn rot_y(a: f32) -> [[f32; 3]; 3] {
    let (s, c) = a.sin_cos();
    [[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]]
}

fn rot_z(a: f32) -> [[f32; 3]; 3] {
    let (s, c) = a.sin_cos();
    [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]]
}

fn mul_mat(a: [[f32; 3]; 3], b: [[f32; 3]; 3]) -> [[f32; 3]; 3] {
    let mut r = [[0.0; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            r[i][j] = a[i][0] * b[0][j] + a[i][1] * b[1][j] + a[i][2] * b[2][j];
        }
    }
    r
}

fn mul_vec(m: [[f32; 3]; 3], v: [f32; 3]) -> [f32; 3] {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

fn parse_canale(nome: &str) -> Option<CanaleBvh> {
    match nome {
        "Xposition" => Some(CanaleBvh::XPos),
        "Yposition" => Some(CanaleBvh::YPos),
        "Zposition" => Some(CanaleBvh::ZPos),
        "Xrotation" => Some(CanaleBvh::XRot),
        "Yrotation" => Some(CanaleBvh::YRot),
        "Zrotation" => Some(CanaleBvh::ZRot),
        _ => None,
    }
}

pub fn carica_bvh(percorso: &Path) -> Esito<AnimazioneBvh> {
    let testo = fs::read_to_string(percorso)?;
    analizza_bvh(&testo)
}

pub fn analizza_bvh(testo: &str) -> Esito<AnimazioneBvh> {
    let mut giunti: Vec<GiuntoBvh> = Vec::new();
    let mut pila: Vec<usize> = Vec::new();
    let mut prossimo_canale = 0usize;
    let mut in_motion = false;
    let mut frame_time = 1.0 / 30.0_f32;
    let mut fotogrammi: Vec<Vec<f32>> = Vec::new();

    for riga_grezza in testo.lines() {
        let riga = riga_grezza.trim();
        if riga.is_empty() {
            continue;
        }
        if !in_motion {
            if riga == "MOTION" {
                in_motion = true;
                continue;
            }
            if let Some(nome) = riga.strip_prefix("ROOT ").or_else(|| riga.strip_prefix("JOINT ")) {
                let padre = pila.last().copied();
                let idx = giunti.len();
                giunti.push(GiuntoBvh {
                    nome: nome.trim().to_string(),
                    padre,
                    offset: [0.0; 3],
                    canali: Vec::new(),
                    inizio_canali: prossimo_canale,
                    e_fine: false,
                });
                pila.push(idx);
            } else if riga.starts_with("End Site") {
                let padre = pila.last().copied();
                let idx = giunti.len();
                giunti.push(GiuntoBvh {
                    nome: "End Site".to_string(),
                    padre,
                    offset: [0.0; 3],
                    canali: Vec::new(),
                    inizio_canali: prossimo_canale,
                    e_fine: true,
                });
                pila.push(idx);
            } else if riga == "}" {
                pila.pop();
            } else if let Some(resto) = riga.strip_prefix("OFFSET ") {
                let nums: Vec<f32> = resto.split_whitespace().filter_map(|s| s.parse::<f32>().ok()).collect();
                if nums.len() >= 3 {
                    if let Some(&corrente) = pila.last() {
                        giunti[corrente].offset = [nums[0], nums[1], nums[2]];
                    }
                }
            } else if let Some(resto) = riga.strip_prefix("CHANNELS ") {
                let parti: Vec<&str> = resto.split_whitespace().collect();
                if parti.len() >= 2 {
                    let canali: Vec<CanaleBvh> = parti[1..].iter().filter_map(|c| parse_canale(c)).collect();
                    if let Some(&corrente) = pila.last() {
                        giunti[corrente].inizio_canali = prossimo_canale;
                        prossimo_canale += canali.len();
                        giunti[corrente].canali = canali;
                    }
                }
            }
        } else if riga.starts_with("Frames:") {
            continue;
        } else if let Some(resto) = riga.strip_prefix("Frame Time:") {
            if let Ok(ft) = resto.trim().parse::<f32>() {
                if ft > 0.0 {
                    frame_time = ft;
                }
            }
        } else {
            let valori: Vec<f32> = riga.split_whitespace().filter_map(|s| s.parse::<f32>().ok()).collect();
            if !valori.is_empty() {
                fotogrammi.push(valori);
            }
        }
    }

    if giunti.is_empty() || fotogrammi.is_empty() {
        return Err(Errore::nuovo("Il file BVH non contiene uno scheletro o fotogrammi validi."));
    }

    // Calcola altezza grezza al frame 0 per normalizzare automaticamente cm -> metri.
    let mut anim = AnimazioneBvh {
        giunti,
        frame_time,
        fotogrammi,
        scala: 1.0,
        terra_y: 0.0,
    };
    let pos0 = anim.posizioni_mondo(0);
    let (mut min_y, mut max_y) = (f32::INFINITY, f32::NEG_INFINITY);
    for p in &pos0 {
        if p[1] < min_y {
            min_y = p[1];
        }
        if p[1] > max_y {
            max_y = p[1];
        }
    }
    let altezza = (max_y - min_y).abs();
    if altezza > 10.0 {
        // BVH in centimetri (come Kimodo SOMA ~170 cm) -> converti in metri
        anim.scala = 0.01;
        anim.terra_y = min_y * 0.01;
    } else if min_y.is_finite() {
        anim.terra_y = min_y;
    }

    Ok(anim)
}

/// Trova il file `.bvh` associato a un asset animazione (principale, extra o file omonimo nella stessa cartella).
pub fn trova_bvh_per_asset(dir_build: &Path, voce: &VoceAsset) -> Option<PathBuf> {
    if voce.percorso.to_ascii_lowercase().ends_with(".bvh") {
        let p = dir_build.join(&voce.percorso);
        if p.is_file() {
            return Some(p);
        }
    }
    for extra in &voce.file_extra {
        if extra.to_ascii_lowercase().ends_with(".bvh") {
            let p = dir_build.join(extra);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    let candidato = dir_build.join(&voce.percorso).with_extension("bvh");
    if candidato.is_file() {
        return Some(candidato);
    }
    None
}
