//! Solo per le verifiche: salva un'immagine della finestra in un file PNG e chiude l'app.
//!
//! Si attiva compilando con `--features istantanea` e impostando `PAGINE_ISTANTANEA=<file.png>`.
//! `PAGINE_VISTA` sceglie cosa mostrare: `valori`, oppure l'indirizzo di una pagina.
//! `PAGINE_FOTO_DOPO_MS` fa la foto dopo quel tempo dalla fine del copione, anche a lavori in corso:
//! serve a fotografare una build mentre gira.
//! `PAGINE_COPIONE` elenca azioni da fare prima della foto, separate da `;`:
//! `apri:<pagina>`, `capisci:<pagina>`, `conferma:<pagina>`, `provata:<pagina>`, `auto`,
//! `build`, `chat:<testo>`, `valore:<pagina>|<chiave>|<numero>`, `valori`, `mappa`.

use std::fs::File;
use std::io::BufWriter;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui;

/// Quanto aspettare a lavori fermi prima della foto: il tempo che serve a disposizione
/// e animazioni (per esempio l'apertura di una finestra) per assestarsi.
const ATTESA: Duration = Duration::from_millis(700);

pub struct Istantanea {
    percorso: PathBuf,
    pub vista: Option<String>,
    pub copione: VecDeque<String>,
    fermo_da: Option<Instant>,
    /// Se impostato, la foto si fa dopo questo tempo anche a lavori in corso.
    durante: Option<Duration>,
    /// Il copione è fermo fino a questo momento (passo `attendi`).
    pausa_fino: Option<Instant>,
    chiesta: bool,
    fatta: Arc<AtomicBool>,
}

impl Istantanea {
    pub fn da_ambiente() -> Option<Self> {
        let percorso = PathBuf::from(std::env::var_os("PAGINE_ISTANTANEA")?);
        Some(Istantanea {
            percorso,
            vista: std::env::var("PAGINE_VISTA").ok(),
            copione: std::env::var("PAGINE_COPIONE")
                .map(|c| c.split(';').map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect())
                .unwrap_or_default(),
            fermo_da: None,
            pausa_fino: None,
            durante: std::env::var("PAGINE_FOTO_DOPO_MS").ok().and_then(|v| v.parse().ok()).map(Duration::from_millis),
            chiesta: false,
            fatta: Arc::new(AtomicBool::new(false)),
        })
    }

    /// Ferma il copione per un poco: serve a far succedere qualcosa a metà di un lavoro.
    pub fn pausa(&mut self, millisecondi: u64) {
        self.pausa_fino = Some(Instant::now() + Duration::from_millis(millisecondi));
    }

    pub fn in_pausa(&self) -> bool {
        self.pausa_fino.map(|fino| Instant::now() < fino).unwrap_or(false)
    }

    /// Da chiamare a ogni fotogramma. `occupato` dice se c'è ancora un lavoro in corso.
    pub fn avanza(&mut self, ctx: &egui::Context, occupato: bool) {
        if self.fatta.load(Ordering::Relaxed) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        ctx.request_repaint();
        // La foto si fa solo a copione finito e a lavori fermi.
        if !self.copione.is_empty() || self.in_pausa() || (occupato && self.durante.is_none()) {
            self.fermo_da = None;
            return;
        }
        let fermo_da = *self.fermo_da.get_or_insert_with(Instant::now);
        let attesa = self.durante.unwrap_or(ATTESA);
        if fermo_da.elapsed() < attesa || self.chiesta {
            return;
        }
        self.chiesta = true;
        let percorso = self.percorso.clone();
        let fatta = self.fatta.clone();
        let da_ridisegnare = ctx.clone();
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |immagine| {
            let esito = File::create(&percorso).map_err(|e| e.to_string()).and_then(|file| {
                let mut codificatore = png::Encoder::new(BufWriter::new(file), immagine.width() as u32, immagine.height() as u32);
                codificatore.set_color(png::ColorType::Rgba);
                codificatore.set_depth(png::BitDepth::Eight);
                let mut scrittore = codificatore.write_header().map_err(|e| e.to_string())?;
                scrittore.write_image_data(immagine.as_raw()).map_err(|e| e.to_string())
            });
            if let Err(e) = esito {
                eprintln!("Non riesco a salvare l'istantanea: {e}");
            }
            fatta.store(true, Ordering::Relaxed);
            da_ridisegnare.request_repaint();
        })));
    }
}
