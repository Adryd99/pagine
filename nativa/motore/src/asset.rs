//! Gestione degli Asset 3D (`.glb`, `.gltf`, `.obj`, `.fbx`) e delle animazioni
//! generate localmente con **NVIDIA Kimodo** su GPU AMD (`kimodo.cpp` Vulkan oppure `kimodo` ROCm).
//!
//! - I modelli 3D vengono copiati in `<dir_codice>/content/models/`.
//! - Le animazioni generate da Kimodo vengono copiate in `<dir_codice>/content/animations/<id>/`.
//! - Il catalogo `asset.json` nella radice del progetto tiene traccia di tutti gli asset
//!   (percorso, metadati 3D/scheletro, pagina collegata, note e parametri Kimodo) e viene
//!   passato automaticamente all'agente AI in Chat e Build.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::agenti::{esegui_con_righe, Interruttore, MESSAGGIO_INTERROTTO};
use crate::build::dir_build_di;
use crate::profili::profilo_di;
use crate::progetto::{assoluto, carica_progetto, leggi_config, scrivi_config, slug, Config, ConfigKimodo};
use crate::{Errore, Esito};

const FILE_CATALOGO: &str = "asset.json";
const ATTESA_KIMODO: Duration = Duration::from_secs(30 * 60);

pub const ESTENSIONI_MODELLI_3D: [&str; 4] = ["glb", "gltf", "obj", "fbx"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TipoAsset {
    Modello3d,
    Animazione,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MetaKimodo {
    pub prompt: String,
    pub durata_secondi: f64,
    pub passi: u32,
    pub seme: i64,
    /// ID dell'asset 3D a cui questa animazione è destinata (opzionale).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modello_asset: Option<String>,
    /// `"vulkan"` (kimodo.cpp AMD), `"rocm"` (kimodo Python AMD), oppure `"cpu"`.
    #[serde(default)]
    pub backend: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct VoceAsset {
    pub id: String,
    pub tipo: TipoAsset,
    /// Percorso relativo dentro la cartella del codice del gioco (es. `content/models/eroe.glb`).
    pub percorso: String,
    /// Eventuali file aggiuntivi collegati (es. `.bvh`, `.fbx` generati da Kimodo).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub file_extra: Vec<String>,
    /// Pagina/dominio del gioco collegato (es. `giocatore/movimento`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pagina: Option<String>,
    /// Note in linguaggio umano (ruolo, scala, orientamento, utilizzo).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// Info estratte dal file 3D (es. `GLB · 2 mesh · 1 scheletro (30 ossa)`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub info_3d: String,
    /// Dimensione in byte del file principale.
    #[serde(default)]
    pub dimensione: u64,
    /// Parametri Kimodo se è un'animazione generata con NVIDIA Kimodo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kimodo: Option<MetaKimodo>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct CatalogoAsset {
    #[serde(default)]
    pub voci: Vec<VoceAsset>,
}

impl CatalogoAsset {
    pub fn modelli(&self) -> Vec<&VoceAsset> {
        self.voci.iter().filter(|v| v.tipo == TipoAsset::Modello3d).collect()
    }

    pub fn animazioni(&self) -> Vec<&VoceAsset> {
        self.voci.iter().filter(|v| v.tipo == TipoAsset::Animazione).collect()
    }

    pub fn voce(&self, id: &str) -> Option<&VoceAsset> {
        self.voci.iter().find(|v| v.id == id)
    }

    /// Riassunto compatto da includere nei prompt dell'agente AI.
    pub fn come_contesto_prompt(&self) -> String {
        if self.voci.is_empty() {
            return "Nessun asset 3D o animazione Kimodo registrato nel progetto.".to_string();
        }
        let mut righe = Vec::new();
        for v in &self.voci {
            let etichetta = match v.tipo {
                TipoAsset::Modello3d => "MODELLO 3D",
                TipoAsset::Animazione => "ANIMAZIONE KIMODO",
            };
            let mut dettagli = vec![format!("file: `{}`", v.percorso)];
            if !v.file_extra.is_empty() {
                dettagli.push(format!("extra: {}", v.file_extra.join(", ")));
            }
            if !v.info_3d.is_empty() {
                dettagli.push(v.info_3d.clone());
            }
            if let Some(p) = &v.pagina {
                dettagli.push(format!("pagina: {p}"));
            }
            if let Some(k) = &v.kimodo {
                if let Some(m) = &k.modello_asset {
                    dettagli.push(format!("modello target: {m}"));
                }
                dettagli.push(format!("durata: {:.1}s, prompt: \"{}\"", k.durata_secondi, k.prompt));
            }
            if !v.note.trim().is_empty() {
                dettagli.push(format!("note: {}", v.note.trim()));
            }
            righe.push(format!("- [{etichetta}] `{}` — {}", v.id, dettagli.join(" | ")));
        }
        righe.join("\n")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TipoKimodo {
    /// `kimodo.cpp` (C++/GGML con backend Vulkan per GPU AMD).
    KimodoCppVulkan,
    /// `kimodo` ufficiale Python con PyTorch ROCm per GPU AMD.
    KimodoPythonRocm,
}

impl TipoKimodo {
    pub fn nome(self) -> &'static str {
        match self {
            TipoKimodo::KimodoCppVulkan => "kimodo.cpp (Vulkan AMD)",
            TipoKimodo::KimodoPythonRocm => "kimodo (PyTorch ROCm AMD)",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatoKimodo {
    pub trovato: bool,
    pub radice: Option<PathBuf>,
    pub tipo: Option<TipoKimodo>,
    pub descrizione: String,
}

#[derive(Debug, Clone)]
pub struct RichiestaKimodo {
    pub nome: String,
    pub prompt: String,
    pub durata_secondi: f64,
    pub passi: u32,
    pub seme: i64,
    /// `"vulkan"`, `"rocm"`, oppure `"cpu"`.
    pub backend: String,
    pub esporta_fbx: bool,
    pub modello_asset: Option<String>,
    pub pagina: Option<String>,
    pub note: String,
}

// ---------------------------------------------------------------- lettura / scrittura catalogo

fn percorso_catalogo(radice: &Path) -> PathBuf {
    radice.join(FILE_CATALOGO)
}

pub fn leggi_catalogo(radice: &Path) -> Esito<CatalogoAsset> {
    let file = percorso_catalogo(radice);
    if !file.exists() {
        return Ok(CatalogoAsset::default());
    }
    let testo = fs::read_to_string(file)?;
    Ok(serde_json::from_str(&testo)?)
}

pub fn scrivi_catalogo(radice: &Path, catalogo: &CatalogoAsset) -> Esito<()> {
    let mut ordinato = catalogo.clone();
    ordinato.voci.sort_by(|a, b| a.id.cmp(&b.id));
    fs::write(percorso_catalogo(radice), format!("{}\n", serde_json::to_string_pretty(&ordinato)?))?;
    Ok(())
}

// ---------------------------------------------------------------- ispezione leggera GLB / glTF

/// Legge velocemente l'intestazione JSON di un `.glb` o `.gltf` per ricavare numero di mesh,
/// materiali, skin/ossa e animazioni senza dipendenze esterne.
pub fn ispeziona_file_3d(percorso: &Path) -> String {
    let ext = percorso
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    let json_val: Option<serde_json::Value> = match ext.as_str() {
        "glb" => leggi_json_da_glb(percorso),
        "gltf" => fs::read_to_string(percorso).ok().and_then(|s| serde_json::from_str(&s).ok()),
        _ => None,
    };

    let Some(val) = json_val else {
        return ext.to_uppercase();
    };

    let mut parti = vec![ext.to_uppercase()];
    if let Some(n) = val.get("meshes").and_then(|v| v.as_array()).map(|a| a.len()).filter(|&n| n > 0) {
        parti.push(format!("{n} mesh"));
    }
    if let Some(n) = val.get("materials").and_then(|v| v.as_array()).map(|a| a.len()).filter(|&n| n > 0) {
        parti.push(if n == 1 { "1 materiale".to_string() } else { format!("{n} materiali") });
    }
    if let Some(skins) = val.get("skins").and_then(|v| v.as_array()).filter(|a| !a.is_empty()) {
        let ossa = skins[0]
            .get("joints")
            .and_then(|j| j.as_array())
            .map(|a| a.len())
            .unwrap_or(0);
        if ossa > 0 {
            parti.push(format!("scheletro ({ossa} ossa)"));
        } else {
            parti.push(format!("{} skin", skins.len()));
        }
    }
    if let Some(n) = val.get("animations").and_then(|v| v.as_array()).map(|a| a.len()).filter(|&n| n > 0) {
        parti.push(if n == 1 { "1 animazione".to_string() } else { format!("{n} animazioni") });
    }
    parti.join(" · ")
}

fn leggi_json_da_glb(percorso: &Path) -> Option<serde_json::Value> {
    let dati = fs::read(percorso).ok()?;
    if dati.len() < 20 || &dati[0..4] != b"glTF" {
        return None;
    }
    let chunk_len = u32::from_le_bytes([dati[12], dati[13], dati[14], dati[15]]) as usize;
    let chunk_type = &dati[16..20];
    if chunk_type != b"JSON" || dati.len() < 20 + chunk_len {
        return None;
    }
    let testo = std::str::from_utf8(&dati[20..20 + chunk_len]).ok()?;
    serde_json::from_str(testo.trim_end_matches('\0')).ok()
}

// ---------------------------------------------------------------- rilevamento Kimodo (AMD)

fn classifica_cartella_kimodo(dir: &Path) -> Option<TipoKimodo> {
    if !dir.is_dir() {
        return None;
    }
    if dir.join("build-win").join("kmd-generate.exe").is_file() || dir.join("kmd-generate").is_file() {
        return Some(TipoKimodo::KimodoCppVulkan);
    }
    if dir.join("venv").join("Scripts").join("python.exe").is_file() && dir.join("gen.ps1").is_file() {
        return Some(TipoKimodo::KimodoPythonRocm);
    }
    if dir.join("gen.ps1").is_file() && dir.join("CMakeLists.txt").is_file() {
        return Some(TipoKimodo::KimodoCppVulkan);
    }
    None
}

/// Rileva l'installazione locale di NVIDIA Kimodo per AMD (`kimodo.cpp` Vulkan oppure `kimodo` ROCm).
pub fn rileva_kimodo(config: &Config) -> StatoKimodo {
    let mut candidati: Vec<PathBuf> = Vec::new();
    if let Some(radice) = config.kimodo.as_ref().and_then(|k| k.radice.as_deref()).map(str::trim).filter(|s| !s.is_empty()) {
        candidati.push(PathBuf::from(radice));
    }
    let preferisce_rocm = config
        .kimodo
        .as_ref()
        .and_then(|k| k.backend.as_deref())
        .map(|b| b.eq_ignore_ascii_case("rocm"))
        .unwrap_or(false);

    if preferisce_rocm {
        candidati.push(PathBuf::from(r"D:\AI\kimodo"));
        candidati.push(PathBuf::from(r"D:\AI\kimodo.cpp"));
    } else {
        candidati.push(PathBuf::from(r"D:\AI\kimodo.cpp"));
        candidati.push(PathBuf::from(r"D:\AI\kimodo"));
    }
    if let Ok(home) = std::env::var("USERPROFILE") {
        candidati.push(PathBuf::from(&home).join("kimodo.cpp"));
        candidati.push(PathBuf::from(&home).join("kimodo"));
    }
    candidati.push(PathBuf::from(r"C:\AI\kimodo.cpp"));

    for dir in candidati {
        if let Some(tipo) = classifica_cartella_kimodo(&dir) {
            return StatoKimodo {
                trovato: true,
                descrizione: format!("{} · {}", tipo.nome(), dir.display()),
                radice: Some(dir),
                tipo: Some(tipo),
            };
        }
    }

    StatoKimodo {
        trovato: false,
        radice: None,
        tipo: None,
        descrizione: "Kimodo (AMD) non rilevato: scegli la cartella di kimodo.cpp o kimodo.".to_string(),
    }
}

/// Salva la configurazione di Kimodo in `progetto.json`.
pub fn salva_config_kimodo(radice: &Path, kimodo: ConfigKimodo) -> Esito<()> {
    let mut cfg = leggi_config(radice)?;
    cfg.kimodo = Some(kimodo);
    scrivi_config(radice, &cfg)
}

// ---------------------------------------------------------------- importazione modelli 3D

/// Importa un modello 3D (`.glb`, `.gltf`, `.obj`, `.fbx`) nella cartella `content/models/`
/// del gioco e lo registra in `asset.json`.
pub fn importa_modello_3d(
    radice: &Path,
    origine: &Path,
    nome_opzionale: Option<&str>,
    pagina: Option<&str>,
    note: &str,
) -> Esito<VoceAsset> {
    let radice = assoluto(radice);
    if !origine.is_file() {
        return Err(Errore(format!("File 3D non trovato: {}", origine.display())));
    }
    let ext = origine
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    if !ESTENSIONI_MODELLI_3D.contains(&ext.as_str()) {
        return Err(Errore(format!(
            "Formato 3D non supportato (.{ext}). Formati supportati: .glb, .gltf, .obj, .fbx."
        )));
    }

    let progetto = carica_progetto(&radice)?;
    let profilo = profilo_di(&progetto.config)?;
    let dir_build = dir_build_di(&radice, profilo.as_ref(), &progetto.config)?;
    let dir_modelli = dir_build.join("content").join("models");
    fs::create_dir_all(&dir_modelli)?;

    let stem_origine = origine.file_stem().and_then(|s| s.to_str()).unwrap_or("modello");
    let id_base = slug(nome_opzionale.map(str::trim).filter(|s| !s.is_empty()).unwrap_or(stem_origine));
    let id = if id_base.is_empty() { "modello_3d".to_string() } else { id_base };

    let nome_dest = format!("{id}.{ext}");
    let dest = dir_modelli.join(&nome_dest);
    fs::copy(origine, &dest)?;

    let mut file_extra = Vec::new();
    // Se è un `.gltf` non incorporato, copia eventuali file `.bin` o `.mtl` omonimi affiancati.
    if matches!(ext.as_str(), "gltf" | "obj") {
        if let Some(parent) = origine.parent() {
            for ext_extra in ["bin", "mtl"] {
                let candidato = parent.join(format!("{stem_origine}.{ext_extra}"));
                if candidato.is_file() {
                    let dest_extra = dir_modelli.join(format!("{id}.{ext_extra}"));
                    if fs::copy(&candidato, &dest_extra).is_ok() {
                        file_extra.push(format!("content/models/{id}.{ext_extra}"));
                    }
                }
            }
        }
    }

    let dimensione = fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
    let info_3d = ispeziona_file_3d(&dest);
    let pagina_pulita = pagina.map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);

    let voce = VoceAsset {
        id: id.clone(),
        tipo: TipoAsset::Modello3d,
        percorso: format!("content/models/{nome_dest}"),
        file_extra,
        pagina: pagina_pulita,
        note: note.trim().to_string(),
        info_3d,
        dimensione,
        kimodo: None,
    };

    let mut catalogo = leggi_catalogo(&radice)?;
    catalogo.voci.retain(|v| v.id != voce.id);
    catalogo.voci.push(voce.clone());
    scrivi_catalogo(&radice, &catalogo)?;

    Ok(voce)
}

/// Rimuove un asset dal catalogo e cancella i relativi file dalla cartella `content/`.
pub fn elimina_asset(radice: &Path, id: &str) -> Esito<()> {
    let radice = assoluto(radice);
    let mut catalogo = leggi_catalogo(&radice)?;
    let Some(pos) = catalogo.voci.iter().position(|v| v.id == id) else {
        return Ok(());
    };
    let voce = catalogo.voci.remove(pos);

    if let Ok(progetto) = carica_progetto(&radice) {
        if let Ok(profilo) = profilo_di(&progetto.config) {
            if let Ok(dir_build) = dir_build_di(&radice, profilo.as_ref(), &progetto.config) {
                let _ = fs::remove_file(dir_build.join(&voce.percorso));
                for extra in &voce.file_extra {
                    let _ = fs::remove_file(dir_build.join(extra));
                }
                if voce.tipo == TipoAsset::Animazione {
                    let dir_anim = dir_build.join("content").join("animations").join(&voce.id);
                    if dir_anim.is_dir() {
                        let _ = fs::remove_dir_all(dir_anim);
                    }
                }
            }
        }
    }

    scrivi_catalogo(&radice, &catalogo)
}

// ---------------------------------------------------------------- generazione animazioni Kimodo (AMD)

/// Costruisce gli argomenti PowerShell per lanciare `gen.ps1` di `kimodo.cpp` (Vulkan AMD) o `kimodo` (ROCm AMD).
pub fn argomenti_kimodo_ps1(
    tipo: TipoKimodo,
    radice_kimodo: &Path,
    id: &str,
    r: &RichiestaKimodo,
) -> Vec<String> {
    let script = radice_kimodo.join("gen.ps1");
    let mut args = vec![
        "-NoProfile".to_string(),
        "-ExecutionPolicy".to_string(),
        "Bypass".to_string(),
        "-File".to_string(),
        script.to_string_lossy().into_owned(),
        "-Prompt".to_string(),
        r.prompt.trim().to_string(),
        "-Name".to_string(),
        id.to_string(),
        "-Seed".to_string(),
        r.seme.to_string(),
    ];
    match tipo {
        TipoKimodo::KimodoCppVulkan => {
            args.push("-Seconds".to_string());
            args.push(format!("{:.2}", r.durata_secondi.clamp(0.5, 20.0)));
            args.push("-Steps".to_string());
            args.push(r.passi.clamp(5, 200).to_string());
            if r.backend.eq_ignore_ascii_case("cpu") {
                args.push("-Cpu".to_string());
            }
            if r.esporta_fbx {
                args.push("-Fbx".to_string());
            }
        }
        TipoKimodo::KimodoPythonRocm => {
            args.push("-Duration".to_string());
            args.push(format!("{:.2}", r.durata_secondi.clamp(0.5, 20.0)));
        }
    }
    args
}

/// Genera un'animazione 3D usando NVIDIA Kimodo su GPU AMD, la importa in
/// `content/animations/<id>/` dentro il progetto e la registra in `asset.json`.
pub fn genera_animazione_kimodo(
    radice: &Path,
    richiesta: &RichiestaKimodo,
    interruttore: Option<&Interruttore>,
    log: &mut dyn FnMut(&str),
) -> Esito<VoceAsset> {
    let radice = assoluto(radice);
    if richiesta.prompt.trim().is_empty() {
        return Err(Errore::nuovo("Scrivi un prompt di movimento per Kimodo (preferibilmente in inglese)."));
    }

    let id = slug(&richiesta.nome);
    if id.is_empty() {
        return Err(Errore::nuovo("Dai un nome valido all'animazione (es. tuffo_salvataggio)."));
    }

    let progetto = carica_progetto(&radice)?;
    let mut cfg_eff = progetto.config.clone();
    if !richiesta.backend.trim().is_empty() {
        let k = cfg_eff.kimodo.get_or_insert_with(ConfigKimodo::default);
        k.backend = Some(richiesta.backend.clone());
    }
    let stato = rileva_kimodo(&cfg_eff);
    let (Some(radice_kimodo), Some(tipo)) = (stato.radice, stato.tipo) else {
        return Err(Errore::nuovo(
            "Installazione di NVIDIA Kimodo (AMD) non trovata. Configura la cartella di kimodo.cpp (es. D:\\AI\\kimodo.cpp) nella sezione Asset 3D.",
        ));
    };

    let script = radice_kimodo.join("gen.ps1");
    if !script.is_file() {
        return Err(Errore(format!(
            "Non trovo lo script gen.ps1 nella cartella di Kimodo: {}",
            radice_kimodo.display()
        )));
    }

    log(&format!("Avvio {} per «{id}»…", tipo.nome()));
    let args = argomenti_kimodo_ps1(tipo, &radice_kimodo, &id, richiesta);

    let righe_condivise = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let righe_per_cb = righe_condivise.clone();
    // Eseguiamo via powershell.exe trasmettendo le righe man mano che arrivano.
    let (tx_log, rx_log) = std::sync::mpsc::channel::<String>();
    let su_riga = Box::new(move |riga: &str| {
        let pulita = riga.trim();
        if !pulita.is_empty() {
            if let Ok(mut v) = righe_per_cb.lock() {
                v.push(pulita.to_string());
            }
            let _ = tx_log.send(pulita.to_string());
        }
    });

    // Eseguiamo in un thread dedicato così dreniamo i log live sul callback `&mut dyn FnMut(&str)`.
    let cmd_dir = radice_kimodo.clone();
    let interr_clone = interruttore.cloned();
    let handle = std::thread::spawn(move || {
        esegui_con_righe(
            "powershell",
            &args,
            Some(&cmd_dir),
            "",
            ATTESA_KIMODO,
            interr_clone.as_ref(),
            Some(su_riga),
        )
    });

    while !handle.is_finished() {
        while let Ok(r) = rx_log.try_recv() {
            log(&r);
        }
        std::thread::sleep(Duration::from_millis(60));
    }
    while let Ok(r) = rx_log.try_recv() {
        log(&r);
    }

    let esito = handle
        .join()
        .map_err(|_| Errore::nuovo("Errore interno durante l'esecuzione di Kimodo."))?;

    if interruttore.map(|i| i.richiesto()).unwrap_or(false) {
        return Err(Errore::nuovo(MESSAGGIO_INTERROTTO));
    }
    if esito.codice != 0 {
        let msg = if esito.errori.trim().is_empty() {
            esito.uscita.trim()
        } else {
            esito.errori.trim()
        };
        let breve: String = msg.chars().take(600).collect();
        return Err(Errore(format!("Kimodo si è fermato con un errore:\n{breve}")));
    }

    // Copia i file generati dentro `<dir_build>/content/animations/<id>/`.
    let profilo = profilo_di(&progetto.config)?;
    let dir_build = dir_build_di(&radice, profilo.as_ref(), &progetto.config)?;
    let dir_dest = dir_build.join("content").join("animations").join(&id);
    fs::create_dir_all(&dir_dest)?;

    let out_kimodo_dir = radice_kimodo.join("out").join(&id);
    let out_kimodo_root = radice_kimodo.join("out");

    let mut copiati: Vec<(String, PathBuf)> = Vec::new();
    for est in ["glb", "bvh", "fbx", "npz"] {
        let candidato_dir = out_kimodo_dir.join(format!("{id}.{est}"));
        let candidato_root = out_kimodo_root.join(format!("{id}.{est}"));
        let sorgente = if candidato_dir.is_file() {
            Some(candidato_dir)
        } else if candidato_root.is_file() {
            Some(candidato_root)
        } else {
            None
        };
        if let Some(src) = sorgente {
            let nome_file = format!("{id}.{est}");
            let dst = dir_dest.join(&nome_file);
            fs::copy(&src, &dst)?;
            copiati.push((format!("content/animations/{id}/{nome_file}"), dst));
        }
    }

    if copiati.is_empty() {
        return Err(Errore(format!(
            "Kimodo ha terminato ma non trovo file .glb/.bvh/.npz in {}",
            out_kimodo_dir.display()
        )));
    }

    // Priorità al `.glb` come file principale (nativo per Ferro / glTF), altrimenti `.bvh` o primo disponibile.
    let (percorso_principale, path_principale) = copiati.remove(0);
    let file_extra: Vec<String> = copiati.into_iter().map(|(rel, _)| rel).collect();
    let dimensione = fs::metadata(&path_principale).map(|m| m.len()).unwrap_or(0);
    let info_3d = ispeziona_file_3d(&path_principale);

    let voce = VoceAsset {
        id: id.clone(),
        tipo: TipoAsset::Animazione,
        percorso: percorso_principale,
        file_extra,
        pagina: richiesta.pagina.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string),
        note: richiesta.note.trim().to_string(),
        info_3d,
        dimensione,
        kimodo: Some(MetaKimodo {
            prompt: richiesta.prompt.trim().to_string(),
            durata_secondi: richiesta.durata_secondi,
            passi: richiesta.passi,
            seme: richiesta.seme,
            modello_asset: richiesta
                .modello_asset
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string),
            backend: if richiesta.backend.trim().is_empty() {
                "vulkan".to_string()
            } else {
                richiesta.backend.clone()
            },
        }),
    };

    let mut catalogo = leggi_catalogo(&radice)?;
    catalogo.voci.retain(|v| v.id != voce.id);
    catalogo.voci.push(voce.clone());
    scrivi_catalogo(&radice, &catalogo)?;

    log(&format!("Animazione «{id}» importata in {}", voce.percorso));
    Ok(voce)
}

/// Prepara un prompt pronto per la Chat AI per integrare nel codice più modelli 3D e/o animazioni insieme.
pub fn prompt_integrazione_multipla(voci: &[&VoceAsset]) -> String {
    if voci.len() == 1 {
        return prompt_integrazione_asset(voci[0]);
    }
    let modelli: Vec<&VoceAsset> = voci.iter().copied().filter(|v| v.tipo == TipoAsset::Modello3d).collect();
    let animazioni: Vec<&VoceAsset> = voci.iter().copied().filter(|v| v.tipo == TipoAsset::Animazione).collect();

    let mut righe = vec!["Integra nel gioco i seguenti asset 3D e animazioni in modo coerente:".to_string()];

    if !modelli.is_empty() {
        righe.push(String::new());
        righe.push("Modelli 3D:".to_string());
        for m in modelli {
            let mut extra = Vec::new();
            if !m.info_3d.is_empty() {
                extra.push(m.info_3d.clone());
            }
            if let Some(p) = &m.pagina {
                extra.push(format!("pagina: {p}"));
            }
            if !m.note.trim().is_empty() {
                extra.push(m.note.trim().to_string());
            }
            let coda = if extra.is_empty() { String::new() } else { format!(" ({})", extra.join(", ")) };
            righe.push(format!("- `{}` (`{}`){coda}", m.id, m.percorso));
        }
    }

    if !animazioni.is_empty() {
        righe.push(String::new());
        righe.push("Animazioni Kimodo:".to_string());
        for a in animazioni {
            let mut extra = Vec::new();
            if !a.file_extra.is_empty() {
                extra.push(format!("extra: {}", a.file_extra.join(", ")));
            }
            if let Some(k) = &a.kimodo {
                if let Some(t) = &k.modello_asset {
                    extra.push(format!("target: {t}"));
                }
                extra.push(format!("{:.1}s", k.durata_secondi));
            }
            if let Some(p) = &a.pagina {
                extra.push(format!("pagina: {p}"));
            }
            let coda = if extra.is_empty() { String::new() } else { format!(" ({})", extra.join(", ")) };
            let prompt_k = a
                .kimodo
                .as_ref()
                .map(|k| format!(" — \"{}\"", k.prompt))
                .unwrap_or_default();
            righe.push(format!("- `{}` (`{}`){coda}{prompt_k}", a.id, a.percorso));
        }
    }

    righe.push(String::new());
    righe.push(
        "Collega modelli e animazioni agli stati/azioni corrispondenti del gioco, verifica compilazione e test, e aggiorna le pagine descrittive."
            .to_string(),
    );
    righe.join("\n")
}

/// Prepara un prompt pronto per la Chat AI per integrare nel codice un modello 3D o un'animazione Kimodo.
pub fn prompt_integrazione_asset(voce: &VoceAsset) -> String {
    match voce.tipo {
        TipoAsset::Modello3d => {
            let pag = voce
                .pagina
                .as_deref()
                .map(|p| format!(" (pagina di riferimento: `{p}`)"))
                .unwrap_or_default();
            let note = if voce.note.trim().is_empty() {
                String::new()
            } else {
                format!(" Note: {}.", voce.note.trim())
            };
            format!(
                "Integra nel gioco il modello 3D `{}` (`{}`{}).{} Collegalo alle entità/prefab giusti, verifica scala e orientamento e aggiorna la pagina descrittiva.",
                voce.id, voce.percorso, pag, note
            )
        }
        TipoAsset::Animazione => {
            let extra = if voce.file_extra.is_empty() {
                String::new()
            } else {
                format!(" (disponibili anche: {})", voce.file_extra.join(", "))
            };
            let target = voce
                .kimodo
                .as_ref()
                .and_then(|k| k.modello_asset.as_deref())
                .map(|m| format!(" sul modello `{m}`"))
                .unwrap_or_default();
            let prompt_k = voce
                .kimodo
                .as_ref()
                .map(|k| format!(" Generata con Kimodo dal prompt: \"{}\".", k.prompt))
                .unwrap_or_default();
            format!(
                "Integra nel gioco l'animazione 3D `{}` (`{}`{}){}.{} Collegala allo stato/azione corrispondente del personaggio e verifica che compili e funzioni correttamente.",
                voce.id, voce.percorso, extra, target, prompt_k
            )
        }
    }
}
