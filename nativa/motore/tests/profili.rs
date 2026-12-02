//! Prove dei profili: cosa scrive il motore per ogni engine e cosa concede agli agenti.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use pagine_motore::agenti::{argomenti_di_lavoro, argomenti_lavoro_agy, argomenti_modello, crea_agente, scelta_per, TipoLavoro};
use pagine_motore::build::dir_build_di;
use pagine_motore::profili::{profilo_di, Controllo, Modulo};
use pagine_motore::progetto::{leggi_config, scrivi_config, Config, ConfigAgente, ConfigFerro, Cursore, SceltaLavoro, Valori};

fn config(motore: &str) -> Config {
    Config { motore: Some(motore.to_string()), ..Default::default() }
}

fn config_ferro() -> Config {
    Config {
        ferro: Some(ConfigFerro { radice: "/engine/ferro".to_string(), gioco: "pugnale_e_veleno".to_string() }),
        ..config("ferro")
    }
}

fn cursore(valore: f64) -> Cursore {
    Cursore { etichetta: "x".to_string(), valore, min: 0.0, max: 10.0, da: String::new() }
}

fn valori() -> Valori {
    let mut v = Valori::new();
    v.insert(
        "armi/pugnale".to_string(),
        BTreeMap::from([
            ("danno".to_string(), cursore(2.0)),
            ("colpi_al_secondo".to_string(), cursore(4.5)),
            ("spinta".to_string(), cursore(-1.0)),
        ]),
    );
    v.insert("effetti/veleno".to_string(), BTreeMap::from([("durata".to_string(), cursore(3.0))]));
    v
}

fn moduli() -> Vec<Modulo> {
    vec![
        Modulo { id: "armi/pugnale".to_string(), slug: "armi_pugnale".to_string() },
        Modulo { id: "effetti/veleno".to_string(), slug: "effetti_veleno".to_string() },
    ]
}

fn file(supporto: &[(String, String)], nome: &str) -> String {
    supporto.iter().find(|(n, _)| n == nome).map(|(_, c)| c.clone()).unwrap()
}

#[test]
fn ferro_il_codice_sta_dentro_la_cartella_games_dell_engine() {
    let c = config_ferro();
    let profilo = profilo_di(&c).unwrap();
    let dir = dir_build_di(Path::new("/progetti/mio"), profilo.as_ref(), &c).unwrap();
    assert_eq!(dir, PathBuf::from("/engine/ferro").join("games").join("pugnale_e_veleno"));
}

#[test]
fn node_e_prova_il_codice_sta_nella_cartella_build_del_progetto() {
    for motore in ["node", "prova"] {
        let c = config(motore);
        let profilo = profilo_di(&c).unwrap();
        assert_eq!(
            dir_build_di(Path::new("/progetti/mio"), profilo.as_ref(), &c).unwrap(),
            Path::new("/progetti/mio").join("build")
        );
    }
}

#[test]
fn ferro_i_cursori_diventano_una_tabella_rust_con_i_numeri_scritti_come_f32() {
    let c = config_ferro();
    let supporto = profilo_di(&c).unwrap().supporto(&valori(), &moduli(), &c).unwrap();
    let testo = file(&supporto, "src/pagine/valori.rs");
    assert!(testo.contains(r#"("armi/pugnale", "danno") => Some(2.0),"#));
    assert!(testo.contains(r#"("armi/pugnale", "colpi_al_secondo") => Some(4.5),"#));
    assert!(testo.contains(r#"("armi/pugnale", "spinta") => Some(-1.0),"#));
    assert!(testo.contains(r#"("effetti/veleno", "durata") => Some(3.0),"#));
    assert!(testo.contains("_ => None,"));
}

#[test]
fn ferro_ogni_pagina_costruita_e_un_modulo_collegato_in_ordine_fisso() {
    let c = config_ferro();
    let supporto = profilo_di(&c).unwrap().supporto(&valori(), &moduli(), &c).unwrap();
    let moduli_rs = file(&supporto, "src/pagine/mod.rs");
    assert!(moduli_rs.contains("pub mod valori;"));
    assert!(moduli_rs.contains("pub mod armi_pugnale;"));
    assert!(moduli_rs.contains("    armi_pugnale::setup(builder);\n    effetti_veleno::setup(builder);"));
    assert!(file(&supporto, "src/lib.rs").contains(r#"name: "pugnale_e_veleno""#));
    assert!(file(&supporto, "src/lib.rs").contains("pagine::setup_all(builder);"));
    assert!(file(&supporto, "Cargo.toml").contains(r#"name = "pugnale_e_veleno""#));
}

#[test]
fn ferro_senza_pagine_e_senza_cursori_i_file_restano_validi() {
    let c = config_ferro();
    let supporto = profilo_di(&c).unwrap().supporto(&Valori::new(), &[], &c).unwrap();
    assert!(file(&supporto, "src/pagine/mod.rs").contains("pub fn setup_all(_builder: &mut AppBuilder) {}"));
    assert!(file(&supporto, "src/pagine/valori.rs").contains("let _ = (pagina, chiave);\n    None"));
}

#[test]
fn ferro_il_controllo_di_una_pagina_e_un_test_rust_eseguito_con_cargo() {
    let c = config_ferro();
    let profilo = profilo_di(&c).unwrap();
    let controllo = profilo.file_controllo("armi_pugnale");
    assert_eq!(controllo, "tests/pagina_armi_pugnale.rs");
    match profilo.controllo(&controllo, &c).unwrap() {
        Controllo::Comando { programma, argomenti, cartella, .. } => {
            assert_eq!(programma, "cargo");
            assert_eq!(argomenti, ["test", "-p", "pugnale_e_veleno", "--test", "pagina_armi_pugnale"]);
            assert_eq!(cartella, Some(PathBuf::from("/engine/ferro")));
        }
        _ => panic!("mi aspettavo un comando"),
    }
}

#[test]
fn ferro_l_agente_puo_leggere_l_engine_e_lanciare_solo_alcuni_comandi_cargo() {
    let c = config_ferro();
    let profilo = profilo_di(&c).unwrap();
    let argomenti = argomenti_di_lavoro(profilo.as_ref(), &c).unwrap();
    assert!(argomenti.contains(&"Read,Write,Edit,Glob,Grep,Bash".to_string()));
    let dove = argomenti.iter().position(|a| a == "--add-dir").unwrap();
    assert_eq!(PathBuf::from(&argomenti[dove + 1]), PathBuf::from("/engine/ferro"));
    assert!(argomenti.contains(&"Bash(cargo check -p pugnale_e_veleno:*)".to_string()));
    assert!(!argomenti.iter().any(|a| a.contains("ferro new") || a.contains("ferro run") || a == "Bash(*)"));
}

#[test]
fn node_l_agente_non_puo_lanciare_comandi() {
    let c = config("node");
    let profilo = profilo_di(&c).unwrap();
    let argomenti = argomenti_di_lavoro(profilo.as_ref(), &c).unwrap();
    assert!(argomenti.contains(&"Read,Write,Edit,Glob,Grep".to_string()));
    assert!(!argomenti.contains(&"--allowedTools".to_string()));
}

#[test]
fn una_configurazione_incompleta_o_un_nome_non_valido_danno_un_errore_chiaro() {
    let senza = config("ferro");
    let profilo = profilo_di(&senza).unwrap();
    assert!(profilo.cartella_build(Path::new("/p"), &senza).unwrap_err().0.contains("manca la voce \"ferro\""));

    let sbagliato = Config {
        ferro: Some(ConfigFerro { radice: "/e".to_string(), gioco: "Il Mio Gioco".to_string() }),
        ..config("ferro")
    };
    assert!(profilo.cartella_build(Path::new("/p"), &sbagliato).unwrap_err().0.contains("non va bene"));
}

#[test]
fn un_motore_sconosciuto_da_un_errore_che_elenca_quelli_disponibili() {
    let errore = profilo_di(&config("unity")).err().unwrap();
    assert!(errore.0.contains("ferro, node, prova"));
}

// ---------------------------------------------------------------- modello e impegno

fn agente_con_scelte() -> ConfigAgente {
    serde_json::from_str(
        r#"{
            "tipo": "claude",
            "modello": "sonnet",
            "impegno": "medium",
            "lavori": {
                "chat": { "modello": "haiku", "impegno": "low" },
                "codice": { "modello": "opus", "impegno": "high" },
                "controlli": { "impegno": "xhigh" }
            }
        }"#,
    )
    .unwrap()
}

#[test]
fn ogni_lavoro_usa_la_sua_scelta_e_altrimenti_quella_generale() {
    let agente = agente_con_scelte();
    let scelta = |lavoro| scelta_per(&agente, lavoro);
    assert_eq!(scelta(TipoLavoro::Chat), (Some("haiku".to_string()), Some("low".to_string())));
    assert_eq!(scelta(TipoLavoro::Codice), (Some("opus".to_string()), Some("high".to_string())));
    // Il riepilogo non ha scelte sue: prende quelle generali.
    assert_eq!(scelta(TipoLavoro::Riepilogo), (Some("sonnet".to_string()), Some("medium".to_string())));
    // I controlli scelgono solo l'impegno: il modello resta quello generale.
    assert_eq!(scelta(TipoLavoro::Controlli), (Some("sonnet".to_string()), Some("xhigh".to_string())));
}

#[test]
fn modello_e_impegno_diventano_argomenti_per_claude_code() {
    let agente = agente_con_scelte();
    assert_eq!(argomenti_modello(&agente, TipoLavoro::Codice, None).unwrap(), ["--model", "opus", "--effort", "high"]);
    // Il modello dato da riga di comando vince, l'impegno resta quello del lavoro.
    assert_eq!(
        argomenti_modello(&agente, TipoLavoro::Chat, Some("fable")).unwrap(),
        ["--model", "fable", "--effort", "low"]
    );
}

#[test]
fn senza_scelte_decide_claude_code() {
    let vuoto = ConfigAgente::default();
    assert!(argomenti_modello(&vuoto, TipoLavoro::Codice, None).unwrap().is_empty());
    // Una voce vuota vale come assente.
    let con_vuoti = ConfigAgente {
        modello: Some("  ".to_string()),
        lavori: BTreeMap::from([("chat".to_string(), SceltaLavoro { modello: Some(String::new()), impegno: None })]),
        ..Default::default()
    };
    assert!(argomenti_modello(&con_vuoti, TipoLavoro::Chat, None).unwrap().is_empty());
}

#[test]
fn un_livello_di_impegno_sconosciuto_da_un_errore_chiaro() {
    let agente = ConfigAgente { impegno: Some("massimissimo".to_string()), ..Default::default() };
    let errore = argomenti_modello(&agente, TipoLavoro::Chat, None).unwrap_err();
    assert!(errore.0.contains("low, medium, high, xhigh, max"));
}

#[test]
fn riscrivere_la_configurazione_conserva_le_voci_sconosciute() {
    let dir = tempfile::TempDir::new().unwrap();
    std::fs::write(
        dir.path().join("progetto.json"),
        r#"{ "nome": "x", "motore": "prova", "appunto": "mio", "agente": { "tipo": "finto", "personale": 7 } }"#,
    )
    .unwrap();
    let mut config = leggi_config(dir.path()).unwrap();
    config.agente.as_mut().unwrap().impegno = Some("high".to_string());
    scrivi_config(dir.path(), &config).unwrap();

    let riletta: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir.path().join("progetto.json")).unwrap()).unwrap();
    assert_eq!(riletta["appunto"], "mio");
    assert_eq!(riletta["agente"]["personale"], 7);
    assert_eq!(riletta["agente"]["impegno"], "high");
    assert_eq!(riletta["agente"]["tipo"], "finto");
}

#[test]
fn agy_crea_agente_riconosce_agy_antigravity_e_gemini() {
    for tipo in ["agy", "antigravity", "gemini"] {
        let mut c = config("prova");
        c.agente = Some(ConfigAgente {
            tipo: Some(tipo.to_string()),
            modello: Some("gemini-4-neon-medium".to_string()),
            ..Default::default()
        });
        let agente = crea_agente(&c, None, None).unwrap();
        assert!(agente.nome().starts_with("agy"), "nome inatteso per {tipo}: {}", agente.nome());
    }
}

#[test]
fn agy_ferro_aggiunge_cartella_engine_e_permessi_di_scrittura() {
    let c = config_ferro();
    let profilo = profilo_di(&c).unwrap();
    let argomenti = argomenti_lavoro_agy(profilo.as_ref(), &c).unwrap();
    assert!(argomenti.contains(&"--mode".to_string()));
    assert!(argomenti.contains(&"accept-edits".to_string()));
    assert!(argomenti.contains(&"--dangerously-skip-permissions".to_string()));
    let dove = argomenti.iter().position(|a| a == "--add-dir").unwrap();
    assert_eq!(PathBuf::from(&argomenti[dove + 1]), PathBuf::from("/engine/ferro"));
}

#[test]
fn agy_node_usa_modalita_accept_edits_senza_bypass_permessi() {
    let c = config("node");
    let profilo = profilo_di(&c).unwrap();
    let argomenti = argomenti_lavoro_agy(profilo.as_ref(), &c).unwrap();
    assert!(argomenti.contains(&"--mode".to_string()));
    assert!(argomenti.contains(&"accept-edits".to_string()));
    assert!(!argomenti.contains(&"--dangerously-skip-permissions".to_string()));
}

#[test]
fn agy_codice_esistente_abilita_esecuzione_comandi_headless() {
    let c = config("codice");
    let profilo = profilo_di(&c).unwrap();
    let argomenti = argomenti_lavoro_agy(profilo.as_ref(), &c).unwrap();
    assert!(argomenti.contains(&"--mode".to_string()));
    assert!(argomenti.contains(&"accept-edits".to_string()));
    assert!(argomenti.contains(&"--dangerously-skip-permissions".to_string()));
}
