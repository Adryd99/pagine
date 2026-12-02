use std::fs;
use std::path::PathBuf;

use pagine_motore::agenti::FintoAgente;
use pagine_motore::chat::{cancella_pagina, scrivi_testo_pagina};
use pagine_motore::flusso::{
    applica_diff_pagine, chat_sviluppa, estrai_da_codice, init_da_gdd, notifica_modifica_manuale,
    prepara_importazione, rileva_progetto_esistente, OpzioniImportazione,
};
use pagine_motore::progetto::{carica_progetto, crea_progetto, leggi_config, Config, ConfigAgente, ConfigFerro};
use pagine_motore::roadmap::{imposta_stato_traguardo, leggi_roadmap, StatoTraguardo, PAGINA_GDD};
use pagine_motore::snapshot::{calcola_diff, AzioneDiff};

fn progetto_temporaneo(nome: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "pagine-flusso-v2-{nome}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let _ = fs::remove_dir_all(&dir);
    let cfg = Config {
        nome: Some(nome.to_string()),
        motore: Some("prova".to_string()),
        agente: Some(ConfigAgente { tipo: Some("finto".to_string()), ..Default::default() }),
        ..Default::default()
    };
    crea_progetto(&dir, cfg).expect("crea progetto di prova")
}

#[test]
fn init_da_gdd_crea_documento_roadmap_e_snapshot() {
    let radice = progetto_temporaneo("init");
    let mut agente = FintoAgente::nuovo();

    let gdd = "# Terre d'Aurora\n\n## Combattimento\n- Pugnale rapido con combo da 3 colpi\n- Veleno sul terzo colpo\n\n## Mondo\n- Zona degli Inferi\n";
    let esito = init_da_gdd(&radice, gdd, &mut agente).expect("init da GDD");

    // Il GDD è marcato come documento
    let prog = carica_progetto(&radice).unwrap();
    let p_gdd = prog.pagina(PAGINA_GDD).expect("pagina GDD");
    assert!(p_gdd.documento);

    // La roadmap ha 2 milestone e 3 traguardi da fare
    assert_eq!(esito.roadmap.milestone.len(), 2);
    assert_eq!(esito.roadmap.avanzamento(), (0, 3));
    assert!(leggi_roadmap(&radice).unwrap().is_some());

    // Lo snapshot iniziale è allineato (0 diff pendenti)
    let diff = calcola_diff(&radice).unwrap();
    assert!(diff.inizializzato);
    assert!(diff.vuoto());

    let _ = fs::remove_dir_all(&radice);
}

#[test]
fn flusso_1_chat_aggiorna_codice_pagine_e_roadmap() {
    let radice = progetto_temporaneo("chat");
    let mut agente = FintoAgente::nuovo();

    let gdd = "## Combattimento\n- Pugnale rapido\n- Schivata\n";
    let init = init_da_gdd(&radice, gdd, &mut agente).unwrap();
    let primo_id = init.roadmap.milestone[0].traguardi[0].id.clone();

    let voce = chat_sviluppa(
        &radice,
        "Implementa il pugnale rapido con combo da 3 colpi",
        None,
        Some(&primo_id),
        &[],
        &mut agente,
        &mut |_| {},
    )
    .expect("chat sviluppa");

    assert!(!voce.file_codice.is_empty());
    assert!(!voce.modifiche.is_empty());
    assert!(!voce.aggiornamenti_roadmap.is_empty());

    let rm = leggi_roadmap(&radice).unwrap().unwrap();
    assert_eq!(rm.avanzamento(), (1, 2));

    // Dopo la chat con sync, pagine e codice risultano sincronizzati
    let diff = calcola_diff(&radice).unwrap();
    assert!(diff.vuoto());

    let _ = fs::remove_dir_all(&radice);
}

#[test]
fn flusso_2_modifiche_manuali_generano_diff_preciso_e_build_chirurgica() {
    let radice = progetto_temporaneo("diff");
    let mut agente = FintoAgente::nuovo();

    let gdd = "## Combattimento\n- Pugnale rapido\n- Scudo pesante\n";
    let init = init_da_gdd(&radice, gdd, &mut agente).unwrap();
    let primo = &init.roadmap.milestone[0].traguardi[0];
    let seconda_pagina = init.roadmap.milestone[0].traguardi[1].pagine[0].clone();

    // Completa il primo traguardo via chat
    chat_sviluppa(&radice, "Costruisci il pugnale", None, Some(&primo.id), &[], &mut agente, &mut |_| {}).unwrap();

    // Ora la persona modifica a mano 1 pagina, ne aggiunge 1 nuova e ne cancella 1
    let prima_pagina = primo.pagine[0].clone();
    scrivi_testo_pagina(&radice, &prima_pagina, "Pugnale rapido.\nIl terzo colpo congela invece di avvelenare.").unwrap();
    notifica_modifica_manuale(&radice, &prima_pagina).unwrap();
    scrivi_testo_pagina(&radice, "magia/fuoco", "Palla di fuoco a corto raggio.").unwrap();
    cancella_pagina(&radice, &seconda_pagina).unwrap();

    // Il traguardo completato toccato dalla modifica manuale passa a DaRiallineare
    let rm = leggi_roadmap(&radice).unwrap().unwrap();
    assert_eq!(rm.traguardo(&primo.id).unwrap().stato, StatoTraguardo::DaRiallineare);

    // Il diff rileva esattamente 3 modifiche
    let diff = calcola_diff(&radice).unwrap();
    assert_eq!(diff.voci.len(), 3);
    assert_eq!(diff.voce(&prima_pagina).unwrap().azione, AzioneDiff::Modificata);
    assert_eq!(diff.voce("magia/fuoco").unwrap().azione, AzioneDiff::Aggiunta);
    assert_eq!(diff.voce(&seconda_pagina).unwrap().azione, AzioneDiff::Rimossa);

    // Build chirurgica da diff
    let esito = applica_diff_pagine(&radice, &mut agente, &mut |_| {}).unwrap();
    assert_eq!(esito.diff_applicato.voci.len(), 3);
    assert!(!esito.file_codice.is_empty());

    // Snapshot riallineato
    let diff_dopo = calcola_diff(&radice).unwrap();
    assert!(diff_dopo.vuoto());

    let _ = fs::remove_dir_all(&radice);
}

#[test]
fn rimandare_un_traguardo_lo_esclude_dal_totale_attivo() {
    let radice = progetto_temporaneo("rimanda");
    let mut agente = FintoAgente::nuovo();

    let gdd = "## Mondo\n- Foreste\n- Inferi\n";
    let init = init_da_gdd(&radice, gdd, &mut agente).unwrap();
    let id_inferi = init.roadmap.milestone[0].traguardi[1].id.clone();

    let rm = imposta_stato_traguardo(&radice, &id_inferi, StatoTraguardo::Rimandato).unwrap();
    assert_eq!(rm.avanzamento(), (0, 1));
    assert_eq!(rm.traguardo(&id_inferi).unwrap().stato, StatoTraguardo::Rimandato);

    let _ = fs::remove_dir_all(&radice);
}

#[test]
fn rileva_e_importa_progetto_ferro_esistente_con_gdd_estrae_pagine_e_avanzamento() {
    let base = std::env::temp_dir().join(format!("pagine-import-ferro-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);

    // Simula un engine Ferro con un gioco già iniziato in `games/lama_oscura`
    fs::create_dir_all(base.join("crates/ferro_app")).unwrap();
    let dir_gioco = base.join("games/lama_oscura");
    fs::create_dir_all(dir_gioco.join("src/combattimento")).unwrap();
    fs::create_dir_all(dir_gioco.join("src/giocatore")).unwrap();
    fs::write(dir_gioco.join("Cargo.toml"), "[package]\nname = \"lama_oscura\"\n").unwrap();
    fs::write(dir_gioco.join("src/giocatore/movimento.rs"), "pub fn move_player() {}\n").unwrap();
    fs::write(dir_gioco.join("src/combattimento/pugnale.rs"), "pub fn slash_dagger() {}\n").unwrap();

    // 1. Rilevamento automatico di Ferro
    let ril = rileva_progetto_esistente(&dir_gioco).expect("rileva ferro");
    assert_eq!(ril.motore, "ferro");
    assert_eq!(ril.ferro_gioco.as_deref(), Some("lama_oscura"));
    assert!(ril.ferro_radice.is_some());
    assert_eq!(ril.file_trovati, 3);

    // 2. Preparazione importazione con GDD nella stessa cartella del gioco
    let gdd = "# Lama Oscura\n\n## Core\n- Movimento del giocatore\n- Pugnale rapido\n- Boss finale drago\n";
    let radice = prepara_importazione(&OpzioniImportazione {
        dir_codice: dir_gioco.clone(),
        dir_progetto: dir_gioco.clone(),
        motore: ril.motore.clone(),
        ferro: Some(ConfigFerro {
            radice: ril.ferro_radice.clone().unwrap(),
            gioco: ril.ferro_gioco.clone().unwrap(),
        }),
        tipo_agente: "finto".to_string(),
        gdd: Some(gdd.to_string()),
    })
    .expect("prepara importazione");

    // 3. Estrazione pagine umane e avanzamento roadmap dal codice esistente
    let mut agente = FintoAgente::nuovo();
    let esito = estrai_da_codice(&radice, &mut agente, &mut |_| {}).expect("estrai da codice");
    assert!(esito.pagine_estratte.contains(&"giocatore/movimento".to_string()));
    assert!(esito.pagine_estratte.contains(&"combattimento/pugnale".to_string()));

    // Movimento e Pugnale risultano già completati dal codice; Boss finale ancora da fare
    let rm = esito.roadmap.expect("roadmap generata");
    assert_eq!(rm.avanzamento(), (2, 3));

    // Pagine e codice partono sincronizzati (0 diff pendenti)
    let diff = calcola_diff(&radice).unwrap();
    assert!(diff.inizializzato);
    assert!(diff.vuoto());

    // Una modifica manuale su una pagina estratta produce subito il diff chirurgico
    scrivi_testo_pagina(&radice, "combattimento/pugnale", "Il pugnale ora infligge anche sanguinamento.").unwrap();
    let diff2 = calcola_diff(&radice).unwrap();
    assert_eq!(diff2.voci.len(), 1);
    assert_eq!(diff2.voce("combattimento/pugnale").unwrap().azione, AzioneDiff::Modificata);

    let _ = fs::remove_dir_all(&base);
}

#[test]
fn importa_codice_generico_nella_stessa_cartella_non_inquina_fotografia() {
    let dir = std::env::temp_dir().join(format!("pagine-import-gen-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("scripts")).unwrap();
    fs::write(dir.join("project.godot"), "config_version=5\n").unwrap();
    fs::write(dir.join("scripts/inventory.gd"), "extends Node\n").unwrap();

    let ril = rileva_progetto_esistente(&dir).expect("rileva godot");
    assert_eq!(ril.motore, "codice");
    assert!(ril.linguaggio.contains("Godot"));

    let radice = prepara_importazione(&OpzioniImportazione {
        dir_codice: dir.clone(),
        dir_progetto: dir.clone(),
        motore: ril.motore,
        ferro: None,
        tipo_agente: "finto".to_string(),
        gdd: None,
    })
    .expect("prepara importazione generica");

    let cfg = leggi_config(&radice).unwrap();
    assert_eq!(cfg.codice.as_deref(), Some("."));

    let mut agente = FintoAgente::nuovo();
    let esito = estrai_da_codice(&radice, &mut agente, &mut |_| {}).expect("estrai da codice");
    assert!(esito.pagine_estratte.contains(&"scripts/inventory".to_string()));
    // Non deve aver incluso progetto.json o pagine/ nell'estrazione
    assert!(!esito.pagine_estratte.iter().any(|p| p.contains("progetto")));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn importa_modello_3d_copia_file_estrae_metadati_glb_e_aggiorna_catalogo() {
    use pagine_motore::asset::{elimina_asset, importa_modello_3d, leggi_catalogo, TipoAsset};

    let radice = progetto_temporaneo("asset3d");
    let glb_src = radice.join("sorgente_eroe.glb");

    // Costruisce un file GLB v2 minimo ma perfettamente valido (header + JSON chunk)
    let json = r#"{"asset":{"version":"2.0"},"meshes":[{}],"materials":[{}],"skins":[{"joints":[0,1,2,3,4]}],"animations":[{}]}"#;
    let mut json_bytes = json.as_bytes().to_vec();
    while json_bytes.len() % 4 != 0 {
        json_bytes.push(b' ');
    }
    let total_len = (12 + 8 + json_bytes.len()) as u32;
    let mut glb = Vec::new();
    glb.extend_from_slice(b"glTF");
    glb.extend_from_slice(&2u32.to_le_bytes());
    glb.extend_from_slice(&total_len.to_le_bytes());
    glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    glb.extend_from_slice(b"JSON");
    glb.extend_from_slice(&json_bytes);
    fs::write(&glb_src, &glb).unwrap();

    let voce = importa_modello_3d(
        &radice,
        &glb_src,
        Some("Giocatore Capitano"),
        Some("giocatore/movimento"),
        "Scala 1.0, rivolto verso +Z",
    )
    .expect("importa modello 3D");

    assert_eq!(voce.id, "giocatore_capitano");
    assert_eq!(voce.tipo, TipoAsset::Modello3d);
    assert_eq!(voce.percorso, "content/models/giocatore_capitano.glb");
    assert!(voce.info_3d.contains("GLB"));
    assert!(voce.info_3d.contains("1 mesh"));
    assert!(voce.info_3d.contains("scheletro (5 ossa)"));
    assert!(voce.info_3d.contains("1 animazione"));
    assert!(radice.join("build/content/models/giocatore_capitano.glb").is_file());

    let cat = leggi_catalogo(&radice).unwrap();
    assert_eq!(cat.modelli().len(), 1);
    assert!(cat.come_contesto_prompt().contains("content/models/giocatore_capitano.glb"));

    elimina_asset(&radice, "giocatore_capitano").unwrap();
    assert!(leggi_catalogo(&radice).unwrap().voci.is_empty());
    assert!(!radice.join("build/content/models/giocatore_capitano.glb").exists());

    let _ = fs::remove_dir_all(&radice);
}

#[test]
fn kimodo_argomenti_vulkan_e_rocm_e_rilevamento() {
    use pagine_motore::asset::{argomenti_kimodo_ps1, rileva_kimodo, RichiestaKimodo, TipoKimodo};
    use pagine_motore::progetto::ConfigKimodo;

    let finta_kimodo = std::env::temp_dir().join(format!("pagine-kimodo-mock-{}", std::process::id()));
    let _ = fs::remove_dir_all(&finta_kimodo);
    fs::create_dir_all(finta_kimodo.join("build-win")).unwrap();
    fs::write(finta_kimodo.join("build-win/kmd-generate.exe"), b"").unwrap();
    fs::write(finta_kimodo.join("gen.ps1"), "").unwrap();

    let cfg = Config {
        kimodo: Some(ConfigKimodo {
            radice: Some(finta_kimodo.to_string_lossy().into_owned()),
            backend: Some("vulkan".to_string()),
            passi: Some(40),
            esporta_fbx: true,
        }),
        ..Default::default()
    };
    let stato = rileva_kimodo(&cfg);
    assert!(stato.trovato);
    assert_eq!(stato.tipo, Some(TipoKimodo::KimodoCppVulkan));

    let req = RichiestaKimodo {
        nome: "tuffo_salvataggio".to_string(),
        prompt: "A volleyball player dives forward to save the ball".to_string(),
        durata_secondi: 3.5,
        passi: 40,
        seme: 77,
        backend: "vulkan".to_string(),
        esporta_fbx: true,
        modello_asset: Some("giocatore_capitano".to_string()),
        pagina: Some("giocatore/movimento".to_string()),
        note: String::new(),
    };
    let args_vk = argomenti_kimodo_ps1(TipoKimodo::KimodoCppVulkan, &finta_kimodo, "tuffo_salvataggio", &req);
    assert!(args_vk.contains(&"-Seconds".to_string()));
    assert!(args_vk.contains(&"3.50".to_string()));
    assert!(args_vk.contains(&"-Steps".to_string()));
    assert!(args_vk.contains(&"40".to_string()));
    assert!(args_vk.contains(&"-Fbx".to_string()));
    assert!(!args_vk.contains(&"-Cpu".to_string()));

    let args_rocm = argomenti_kimodo_ps1(TipoKimodo::KimodoPythonRocm, &finta_kimodo, "tuffo_salvataggio", &req);
    assert!(args_rocm.contains(&"-Duration".to_string()));

    let _ = fs::remove_dir_all(&finta_kimodo);
}

#[test]
fn bvh_analizza_scheletro_kimodo_e_calcola_posizioni_3d() {
    use pagine_motore::bvh::analizza_bvh;

    let campione = r#"HIERARCHY
ROOT Hips
{
    OFFSET 0.0 0.0 0.0
    CHANNELS 6 Xposition Yposition Zposition Zrotation Xrotation Yrotation
    JOINT Spine1
    {
        OFFSET 0.0 50.0 0.0
        CHANNELS 3 Zrotation Xrotation Yrotation
        JOINT Head
        {
            OFFSET 0.0 120.0 0.0
            CHANNELS 3 Zrotation Xrotation Yrotation
            End Site
            {
                OFFSET 0.0 10.0 0.0
            }
        }
    }
}
MOTION
Frames: 2
Frame Time: 0.033333
0.0 90.0 0.0 0.0 0.0 0.0 0.0 0.0 0.0 0.0 0.0 0.0
0.0 140.0 0.0 0.0 0.0 0.0 0.0 0.0 0.0 0.0 0.0 0.0
"#;
    let anim = analizza_bvh(campione).expect("parse bvh");
    assert_eq!(anim.num_fotogrammi(), 2);
    assert!((anim.scala - 0.01).abs() < 1e-5);
    let p0 = anim.posizioni_mondo(0);
    let p1 = anim.posizioni_mondo(1);
    // Nel secondo frame il personaggio è salito di 50 cm = 0.50 m
    assert!(((p1[0][1] - p0[0][1]) - 0.5).abs() < 1e-3);
}
