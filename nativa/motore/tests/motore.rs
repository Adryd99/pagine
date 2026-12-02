//! Prove del motore, fatte con l'agente finto: nessuna AI, risultati sempre uguali.
//! Verificano la promessa principale: si ricostruisce solo ciò che cambia.

use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};

use pagine_motore::agenti::{Chiamate, FintoAgente, Guasto, Interruttore, RichiestaArchivia};
use pagine_motore::blocco::{leggi_blocco, piano, stato_pagina, Stato, ID_INSIEME};
use pagine_motore::build::{
    build, build_interrompibile, capisci, conferma, imposta_valore, leggi_file_build, struttura_build, EsitoBreve, EsitoPagina, Evento,
    Origine, Passo, Resoconto,
};
use pagine_motore::guida::leggi_guida;
use pagine_motore::chat::{
    annulla, archivia, indirizzo_pulito, leggi_storia, rispondi_alle_domande, scrivi_testo_pagina, storia_di, SCAMBI_RICORDATI,
};
use pagine_motore::progetto::{carica_progetto, imposta_documento, leggi_valori};
use tempfile::TempDir;

const PAGINE_BASE: [(&str, &str); 4] = [
    ("personaggi/protagonista.md", "Il protagonista corre e salta."),
    ("armi/pugnale.md", "Il pugnale è rapido.\nvalore danno 2"),
    ("effetti/veleno.md", "Il veleno toglie vita nel tempo."),
    ("relazioni/armi-effetti.md", "Un'arma può applicare uno o più effetti."),
];

fn scrivi(radice: &Path, rel: &str, testo: &str) {
    let file = radice.join(rel);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, testo).unwrap();
}

fn nuovo_progetto(pagine: &[(&str, &str)]) -> TempDir {
    let dir = TempDir::new().unwrap();
    scrivi(dir.path(), "progetto.json", r#"{ "nome": "prova", "motore": "prova", "agente": { "tipo": "finto" } }"#);
    scrivi(dir.path(), "valori.json", "{}");
    for (rel, testo) in pagine {
        scrivi(dir.path(), &format!("pagine/{rel}"), testo);
    }
    dir
}

/// Fa una build con un agente finto nuovo e restituisce resoconto e chiamate ricevute.
fn costruisci(radice: &Path, auto: bool) -> (Resoconto, Chiamate) {
    costruisci_con(radice, auto, None)
}

fn costruisci_con(radice: &Path, auto: bool, sabota: Option<(&str, &str)>) -> (Resoconto, Chiamate) {
    let chiamate = Arc::new(Mutex::new(Chiamate::default()));
    let mut agente = FintoAgente {
        chiamate: chiamate.clone(),
        sabota: sabota.map(|(pagina, file)| (pagina.to_string(), file.to_string())),
        ..Default::default()
    };
    let resoconto = build(radice, &mut agente, auto, &mut |_| {}).unwrap();
    let viste = chiamate.lock().unwrap().clone();
    (resoconto, viste)
}

fn codice(radice: &Path, rel: &str) -> String {
    fs::read_to_string(radice.join("build").join(rel)).unwrap()
}

fn costruite(resoconto: &Resoconto) -> Vec<String> {
    resoconto
        .pagine
        .iter()
        .filter(|p| matches!(p.esito, EsitoPagina::Costruita { .. }))
        .map(|p| p.id.clone())
        .collect()
}

#[test]
fn la_prima_build_costruisce_tutto_la_seconda_niente() {
    let dir = nuovo_progetto(&PAGINE_BASE);
    let (primo, _) = costruisci(dir.path(), true);
    assert_eq!(costruite(&primo), ["armi/pugnale", "effetti/veleno", "personaggi/protagonista"]);
    assert!(primo
        .pagine
        .iter()
        .all(|p| matches!(p.esito, EsitoPagina::Costruita { controlli_eseguiti: true, tentativi: 1, .. })));

    let (secondo, chiamate) = costruisci(dir.path(), true);
    assert!(secondo.pagine.is_empty());
    assert_eq!(chiamate, Chiamate::default());
}

#[test]
fn cambiare_una_pagina_ricostruisce_solo_quella() {
    let dir = nuovo_progetto(&PAGINE_BASE);
    costruisci(dir.path(), true);
    let veleno_prima = codice(dir.path(), "effetti_veleno.txt");
    let protagonista_prima = codice(dir.path(), "personaggi_protagonista.txt");

    scrivi(dir.path(), "pagine/armi/pugnale.md", "Il pugnale è rapido e silenzioso.\nvalore danno 2");
    let (resoconto, chiamate) = costruisci(dir.path(), true);

    assert_eq!(chiamate.scrivi, ["armi/pugnale"]);
    assert_eq!(costruite(&resoconto), ["armi/pugnale"]);
    assert_eq!(codice(dir.path(), "effetti_veleno.txt"), veleno_prima);
    assert_eq!(codice(dir.path(), "personaggi_protagonista.txt"), protagonista_prima);
    assert!(codice(dir.path(), "armi_pugnale.txt").contains("silenzioso"));
}

#[test]
fn cambiare_una_relazione_ricostruisce_i_due_domini_che_collega() {
    let dir = nuovo_progetto(&PAGINE_BASE);
    costruisci(dir.path(), true);

    scrivi(dir.path(), "pagine/relazioni/armi-effetti.md", "Un'arma può applicare un solo effetto alla volta.");
    let (_, chiamate) = costruisci(dir.path(), true);

    assert_eq!(chiamate.scrivi, ["armi/pugnale", "effetti/veleno"]);
    // Il testo delle pagine non è cambiato: il riepilogo già confermato resta valido.
    assert!(chiamate.capisci.is_empty());
}

#[test]
fn cambiare_un_cursore_non_ricostruisce_nulla() {
    let dir = nuovo_progetto(&PAGINE_BASE);
    costruisci(dir.path(), true);
    assert_eq!(leggi_valori(dir.path()).unwrap()["armi/pugnale"]["danno"].valore, 2.0);

    imposta_valore(dir.path(), "armi/pugnale", "danno", 7.0).unwrap();

    let (resoconto, chiamate) = costruisci(dir.path(), true);
    assert!(resoconto.pagine.is_empty());
    assert_eq!(chiamate, Chiamate::default());
    let nella_build: serde_json::Value = serde_json::from_str(&codice(dir.path(), "valori.json")).unwrap();
    assert_eq!(nella_build["armi/pugnale"]["danno"]["valore"], 7.0);
}

#[test]
fn spostare_una_pagina_non_ricostruisce_nulla() {
    let dir = nuovo_progetto(&PAGINE_BASE);
    costruisci(dir.path(), true);

    fs::create_dir_all(dir.path().join("pagine/armi/lame")).unwrap();
    fs::rename(dir.path().join("pagine/armi/pugnale.md"), dir.path().join("pagine/armi/lame/pugnale.md")).unwrap();

    let (resoconto, chiamate) = costruisci(dir.path(), true);
    assert_eq!(resoconto.spostate, [("armi/pugnale".to_string(), "armi/lame/pugnale".to_string())]);
    assert!(resoconto.pagine.is_empty());
    assert!(chiamate.scrivi.is_empty());
    // I cursori restano sotto la chiave di prima: il codice già scritto li trova ancora.
    assert!(leggi_valori(dir.path()).unwrap().contains_key("armi/pugnale"));
}

#[test]
fn senza_conferma_la_build_aspetta_dopo_la_conferma_costruisce() {
    let dir = nuovo_progetto(&[("armi/pugnale.md", "Il pugnale è rapido.")]);
    let (primo, chiamate) = costruisci(dir.path(), false);
    assert!(matches!(primo.pagine[0].esito, EsitoPagina::DaConfermare { .. }));
    assert!(chiamate.scrivi.is_empty());

    conferma(dir.path(), "armi/pugnale").unwrap();
    let (secondo, chiamate) = costruisci(dir.path(), false);
    assert_eq!(costruite(&secondo), ["armi/pugnale"]);
    // Il riepilogo c'era già: non viene chiesto di nuovo.
    assert!(chiamate.capisci.is_empty());
}

#[test]
fn una_domanda_aperta_ferma_la_pagina_anche_con_la_conferma_automatica() {
    let dir = nuovo_progetto(&[("armi/pugnale.md", "Il pugnale è rapido.\n?? Quanto è rapido?")]);
    let (resoconto, chiamate) = costruisci(dir.path(), true);
    assert_eq!(
        resoconto.pagine[0].esito,
        EsitoPagina::Domande { domande: vec!["Quanto è rapido?".to_string()] }
    );
    assert!(chiamate.scrivi.is_empty());
    assert!(conferma(dir.path(), "armi/pugnale").unwrap_err().0.contains("domande aperte"));
}

#[test]
fn un_agente_non_puo_rovinare_il_codice_di_un_altra_pagina() {
    let dir = nuovo_progetto(&PAGINE_BASE);
    costruisci(dir.path(), true);
    let veleno_prima = codice(dir.path(), "effetti_veleno.txt");

    scrivi(dir.path(), "pagine/armi/pugnale.md", "Il pugnale è rapido e affilato.\nvalore danno 2");
    let (resoconto, _) = costruisci_con(dir.path(), true, Some(("armi/pugnale", "effetti_veleno.txt")));

    assert_eq!(codice(dir.path(), "effetti_veleno.txt"), veleno_prima);
    assert_eq!(costruite(&resoconto), ["armi/pugnale"]);
    assert!(resoconto.pagine[0].avvisi[0].contains("effetti_veleno.txt"));
    let blocco = leggi_blocco(dir.path()).unwrap();
    assert!(!blocco.pagine["armi/pugnale"].file.contains(&"effetti_veleno.txt".to_string()));
}

#[test]
fn un_agente_non_puo_toccare_i_file_del_motore() {
    let dir = nuovo_progetto(&PAGINE_BASE);
    costruisci(dir.path(), true);
    let valori_prima = codice(dir.path(), "valori.json");

    scrivi(dir.path(), "pagine/armi/pugnale.md", "Il pugnale è rapido e leggero.\nvalore danno 2");
    let (resoconto, _) = costruisci_con(dir.path(), true, Some(("armi/pugnale", "valori.json")));

    assert_eq!(codice(dir.path(), "valori.json"), valori_prima);
    assert!(resoconto.pagine[0].avvisi[0].contains("valori.json"));
}

#[test]
fn se_i_controlli_non_passano_il_codice_resta_com_era() {
    let dir = nuovo_progetto(&PAGINE_BASE);
    costruisci(dir.path(), true);
    let pugnale_prima = codice(dir.path(), "armi_pugnale.txt");

    scrivi(dir.path(), "pagine/armi/pugnale.md", "Il pugnale è rapido.\nFALLISCE\nvalore danno 2");
    let (resoconto, chiamate) = costruisci(dir.path(), true);

    assert!(matches!(resoconto.pagine[0].esito, EsitoPagina::Fallita { tentativi: 3, .. }));
    assert_eq!(chiamate.scrivi.len(), 3);
    assert_eq!(chiamate.controlla.len(), 1);
    assert_eq!(codice(dir.path(), "armi_pugnale.txt"), pugnale_prima);

    let progetto = carica_progetto(dir.path()).unwrap();
    let blocco = leggi_blocco(dir.path()).unwrap();
    let pugnale = progetto.pagina("armi/pugnale").unwrap();
    assert_eq!(stato_pagina(pugnale, &blocco).0, Stato::DaRivedere);
    assert_eq!(piano(&progetto, &blocco), ["armi/pugnale"]);
}

#[test]
fn una_pagina_che_fallisce_alla_prima_build_non_lascia_codice() {
    let dir = nuovo_progetto(&[("armi/pugnale.md", "Il pugnale è rapido.\nFALLISCE")]);
    let (resoconto, _) = costruisci(dir.path(), true);
    assert!(matches!(resoconto.pagine[0].esito, EsitoPagina::Fallita { .. }));
    assert!(!dir.path().join("build/armi_pugnale.txt").exists());
    assert!(!dir.path().join("build/controlli/armi_pugnale.txt").exists());
}

#[test]
fn cancellare_una_pagina_cancella_il_suo_codice() {
    let dir = nuovo_progetto(&PAGINE_BASE);
    costruisci(dir.path(), true);
    assert!(dir.path().join("build/effetti_veleno.txt").exists());

    fs::remove_file(dir.path().join("pagine/effetti/veleno.md")).unwrap();
    let (resoconto, _) = costruisci(dir.path(), true);
    assert_eq!(resoconto.rimosse, ["effetti/veleno"]);
    assert!(!dir.path().join("build/effetti_veleno.txt").exists());
    assert!(!dir.path().join("build/controlli/effetti_veleno.txt").exists());
}

// ---------------------------------------------------------------- chat

#[test]
fn la_chat_archivia_nella_pagina_giusta_crea_quelle_che_mancano_e_si_annulla() {
    let dir = nuovo_progetto(&PAGINE_BASE);
    let mut agente = FintoAgente::nuovo();
    let voce = archivia(
        dir.path(),
        "armi/pugnale: Il terzo colpo avvelena.\narmi/spada: Una lama lenta e pesante.",
        &mut agente,
        None,
        &[],
    )
    .unwrap();

    let fatte: Vec<(&str, &str)> = voce.modifiche.iter().map(|m| (m.pagina.as_str(), m.azione.as_str())).collect();
    assert_eq!(fatte, [("armi/pugnale", "aggiornata"), ("armi/spada", "creata")]);
    assert_eq!(
        fs::read_to_string(dir.path().join("pagine/armi/pugnale.md")).unwrap(),
        "Il pugnale è rapido.\nvalore danno 2\nIl terzo colpo avvelena.\n"
    );
    assert!(dir.path().join("pagine/armi/spada.md").exists());

    let annullata = annulla(dir.path(), &voce.id).unwrap();
    assert!(annullata.annullato);
    assert_eq!(
        fs::read_to_string(dir.path().join("pagine/armi/pugnale.md")).unwrap(),
        "Il pugnale è rapido.\nvalore danno 2\n"
    );
    assert!(!dir.path().join("pagine/armi/spada.md").exists());
    assert!(annulla(dir.path(), &voce.id).is_err());
}

#[test]
fn un_messaggio_che_tocca_due_volte_la_stessa_pagina_si_annulla_per_intero() {
    let dir = nuovo_progetto(&PAGINE_BASE);
    let mut agente = FintoAgente::nuovo();
    let voce =
        archivia(dir.path(), "nemici/lupo: Attacca in branco.\nnemici/lupo: Fugge se resta solo.", &mut agente, None, &[]).unwrap();
    assert_eq!(
        fs::read_to_string(dir.path().join("pagine/nemici/lupo.md")).unwrap(),
        "Attacca in branco.\nFugge se resta solo.\n"
    );
    annulla(dir.path(), &voce.id).unwrap();
    assert!(!dir.path().join("pagine/nemici/lupo.md").exists());
}

#[test]
fn l_annullamento_si_rifiuta_se_la_pagina_e_cambiata_nel_frattempo() {
    let dir = nuovo_progetto(&PAGINE_BASE);
    let mut agente = FintoAgente::nuovo();
    let voce = archivia(dir.path(), "armi/pugnale: Il terzo colpo avvelena.", &mut agente, None, &[]).unwrap();
    scrivi_testo_pagina(dir.path(), "armi/pugnale", "Testo riscritto a mano.").unwrap();
    assert!(annulla(dir.path(), &voce.id).unwrap_err().0.contains("è cambiata dopo"));
}

#[test]
fn un_messaggio_senza_indirizzo_va_nella_pagina_aperta() {
    let dir = nuovo_progetto(&PAGINE_BASE);
    let mut agente = FintoAgente::nuovo();
    let voce = archivia(dir.path(), "Il veleno rallenta anche il bersaglio.", &mut agente, Some("effetti/veleno"), &[]).unwrap();
    assert_eq!(voce.modifiche[0].pagina, "effetti/veleno");
    assert!(fs::read_to_string(dir.path().join("pagine/effetti/veleno.md")).unwrap().contains("rallenta"));
}

#[test]
fn un_messaggio_senza_indirizzo_segue_il_filo_della_conversazione() {
    let dir = nuovo_progetto(&PAGINE_BASE);
    let mut agente = FintoAgente::nuovo();
    archivia(dir.path(), "armi/spada: Una lama lenta e pesante.", &mut agente, None, &[]).unwrap();
    // Nessuna pagina aperta: «anche» si riferisce alla spada di cui si parlava.
    let seconda = archivia(dir.path(), "Colpisce anche due nemici insieme.", &mut agente, None, &[]).unwrap();
    assert_eq!(seconda.modifiche[0].pagina, "armi/spada");
    assert_eq!(
        fs::read_to_string(dir.path().join("pagine/armi/spada.md")).unwrap(),
        "Una lama lenta e pesante.\nColpisce anche due nemici insieme.\n"
    );
}

#[test]
fn un_messaggio_annullato_non_fa_piu_da_filo_del_discorso() {
    let dir = nuovo_progetto(&PAGINE_BASE);
    let mut agente = FintoAgente::nuovo();
    archivia(dir.path(), "armi/pugnale: Il terzo colpo avvelena.", &mut agente, None, &[]).unwrap();
    let spada = archivia(dir.path(), "armi/spada: Una lama lenta e pesante.", &mut agente, None, &[]).unwrap();
    annulla(dir.path(), &spada.id).unwrap();
    let dopo = archivia(dir.path(), "Si può lanciare.", &mut agente, None, &[]).unwrap();
    assert_eq!(dopo.modifiche[0].pagina, "armi/pugnale");
}

#[test]
fn le_istruzioni_per_l_archivista_contengono_conversazione_e_pagina_aperta() {
    let dir = nuovo_progetto(&PAGINE_BASE);
    let mut agente = FintoAgente::nuovo();
    archivia(dir.path(), "armi/spada: Una lama lenta e pesante.", &mut agente, None, &[]).unwrap();
    let progetto = carica_progetto(dir.path()).unwrap();
    let storia = leggi_storia(dir.path()).unwrap();
    let testo = pagine_motore::prompt::archivia(&RichiestaArchivia {
        messaggio: "Falla più veloce.",
        progetto: &progetto,
        storia: &storia,
        pagina_aperta: Some("armi/spada"),
        allegati: &[],
        contesto: Default::default(),
    });
    assert!(testo.contains("Persona: armi/spada: Una lama lenta e pesante."));
    assert!(testo.contains("hai scritto in armi/spada: Una lama lenta e pesante."));
    assert!(testo.contains("La persona ha aperta la pagina \"armi/spada\"."));
    assert!(testo.contains("Falla più veloce."));
}

#[test]
fn l_agente_vede_solo_gli_ultimi_scambi() {
    let dir = nuovo_progetto(&PAGINE_BASE);
    let mut agente = FintoAgente::nuovo();
    for i in 0..(SCAMBI_RICORDATI + 3) {
        archivia(dir.path(), &format!("generale/note: riga {i}"), &mut agente, None, &[]).unwrap();
    }
    let storia = leggi_storia(dir.path()).unwrap();
    assert_eq!(storia.len(), SCAMBI_RICORDATI + 3);
    // Si controlla il confine che usa `archivia`: la finestra parte dopo i primi tre.
    let da = storia.len().saturating_sub(SCAMBI_RICORDATI);
    assert_eq!(storia[da].messaggio, "generale/note: riga 3");
}

#[test]
fn gli_indirizzi_non_escono_dalla_cartella_delle_pagine() {
    assert_eq!(indirizzo_pulito("../../fuori").unwrap(), "fuori");
    assert_eq!(indirizzo_pulito("Armi/Spada Lunga.md").unwrap(), "armi/spada-lunga");
    assert_eq!(indirizzo_pulito("personaggi\\città").unwrap(), "personaggi/citta");
    assert!(indirizzo_pulito("../..").is_err());
}

// ---------------------------------------------------------------- risposte alle domande

#[test]
fn rispondere_a_una_domanda_la_scrive_nella_pagina_e_la_domanda_sparisce() {
    let dir = nuovo_progetto(&[("armi/pugnale.md", "Il pugnale è rapido.\n?? Quanto è rapido?\n?? Si può lanciare?")]);
    let mut agente = FintoAgente::nuovo();
    let (primo, _) = capisci(dir.path(), "armi/pugnale", &mut agente).unwrap();
    assert_eq!(primo.domande, ["Quanto è rapido?", "Si può lanciare?"]);

    let scritte = rispondi_alle_domande(
        dir.path(),
        "armi/pugnale",
        &[("Quanto è rapido?".to_string(), "Tre colpi al secondo.".to_string()), ("Si può lanciare?".to_string(), "  ".to_string())],
    )
    .unwrap();
    assert_eq!(scritte, 1);
    assert_eq!(
        fs::read_to_string(dir.path().join("pagine/armi/pugnale.md")).unwrap(),
        "Il pugnale è rapido.\n?? Quanto è rapido?\n?? Si può lanciare?\n\nChiarimenti:\n- Quanto è rapido? Tre colpi al secondo.\n"
    );

    // Il riepilogo rifatto non ripete la domanda che ha avuto risposta; l'altra resta.
    let (secondo, _) = capisci(dir.path(), "armi/pugnale", &mut agente).unwrap();
    assert_eq!(secondo.domande, ["Si può lanciare?"]);

    rispondi_alle_domande(dir.path(), "armi/pugnale", &[("Si può lanciare?".to_string(), "No.".to_string())]).unwrap();
    let testo = fs::read_to_string(dir.path().join("pagine/armi/pugnale.md")).unwrap();
    // Il titolo dei chiarimenti compare una volta sola.
    assert_eq!(testo.matches("Chiarimenti:").count(), 1);
    assert!(testo.ends_with("- Quanto è rapido? Tre colpi al secondo.\n- Si può lanciare? No.\n"));
    let (terzo, _) = capisci(dir.path(), "armi/pugnale", &mut agente).unwrap();
    assert!(terzo.domande.is_empty());
    conferma(dir.path(), "armi/pugnale").unwrap();
}

#[test]
fn senza_risposte_la_pagina_non_viene_toccata() {
    let dir = nuovo_progetto(&[("armi/pugnale.md", "Il pugnale è rapido.")]);
    let prima = fs::read_to_string(dir.path().join("pagine/armi/pugnale.md")).unwrap();
    assert_eq!(rispondi_alle_domande(dir.path(), "armi/pugnale", &[("Quanto?".to_string(), String::new())]).unwrap(), 0);
    assert_eq!(fs::read_to_string(dir.path().join("pagine/armi/pugnale.md")).unwrap(), prima);
    assert!(rispondi_alle_domande(dir.path(), "armi/assente", &[("a".to_string(), "b".to_string())]).is_err());
}

#[test]
fn le_istruzioni_del_riepilogo_spiegano_i_chiarimenti() {
    let dir = nuovo_progetto(&[("armi/pugnale.md", "Il pugnale è rapido.\n\nChiarimenti:\n- Quanto è rapido? Tre colpi al secondo.")]);
    let progetto = carica_progetto(dir.path()).unwrap();
    let pagina = progetto.pagina("armi/pugnale").unwrap();
    let valori = leggi_valori(dir.path()).unwrap();
    let testo = pagine_motore::prompt::capisci(&pagine_motore::agenti::RichiestaCapisci {
        pagina,
        chiave: "armi/pugnale",
        relazioni: Vec::new(),
        valori_esistenti: &valori,
    });
    assert!(testo.contains("non rifare le stesse domande"));
    assert!(testo.contains("- Quanto è rapido? Tre colpi al secondo."));
}

#[test]
fn una_domanda_in_chat_e_la_sua_risposta_restano_nel_filo_del_discorso() {
    let dir = nuovo_progetto(&PAGINE_BASE);
    let mut agente = FintoAgente::nuovo();
    let domanda = archivia(dir.path(), "?? Di quale arma parli?", &mut agente, None, &[]).unwrap();
    assert_eq!(domanda.domande, ["Di quale arma parli?"]);
    assert!(domanda.modifiche.is_empty());

    let progetto = carica_progetto(dir.path()).unwrap();
    let storia = leggi_storia(dir.path()).unwrap();
    let testo = pagine_motore::prompt::archivia(&RichiestaArchivia {
        messaggio: "In risposta a «Di quale arma parli?»: del pugnale.",
        progetto: &progetto,
        storia: &storia,
        pagina_aperta: None,
        allegati: &[],
        contesto: Default::default(),
    });
    assert!(testo.contains("hai chiesto: Di quale arma parli?"));
    assert!(testo.contains("In risposta a «Di quale arma parli?»: del pugnale."));
}

// ---------------------------------------------------------------- una chat per pagina

#[test]
fn ogni_pagina_ha_la_sua_chat_e_quella_generale_resta_a_parte() {
    let dir = nuovo_progetto(&PAGINE_BASE);
    let mut agente = FintoAgente::nuovo();
    archivia(dir.path(), "armi/spada: Una lama lenta e pesante.", &mut agente, None, &[]).unwrap();
    archivia(dir.path(), "Rallenta il bersaglio.", &mut agente, Some("effetti/veleno"), &[]).unwrap();
    archivia(dir.path(), "Brilla al buio.", &mut agente, Some("armi/pugnale"), &[]).unwrap();

    let storia = leggi_storia(dir.path()).unwrap();
    let messaggi = |argomento: Option<&str>| -> Vec<String> {
        storia_di(&storia, argomento).iter().map(|v| v.messaggio.clone()).collect()
    };
    assert_eq!(messaggi(None), ["armi/spada: Una lama lenta e pesante."]);
    assert_eq!(messaggi(Some("effetti/veleno")), ["Rallenta il bersaglio."]);
    assert_eq!(messaggi(Some("armi/pugnale")), ["Brilla al buio."]);
    assert!(messaggi(Some("personaggi/protagonista")).is_empty());
}

#[test]
fn il_filo_del_discorso_non_passa_da_una_chat_all_altra() {
    let dir = nuovo_progetto(&PAGINE_BASE);
    let mut agente = FintoAgente::nuovo();
    // Nella chat del pugnale si parla del pugnale.
    archivia(dir.path(), "Brilla al buio.", &mut agente, Some("armi/pugnale"), &[]).unwrap();
    // Nella chat generale non c'è ancora nessun discorso: il messaggio non segue quello del pugnale.
    let generale = archivia(dir.path(), "Il gioco è ambientato di notte.", &mut agente, None, &[]).unwrap();
    assert_eq!(generale.modifiche[0].pagina, "generale/appunti");
}

// ---------------------------------------------------------------- allegati

#[test]
fn gli_allegati_vengono_copiati_nel_progetto_e_passati_all_agente() {
    let dir = nuovo_progetto(&PAGINE_BASE);
    let fuori = TempDir::new().unwrap();
    let schizzo = fuori.path().join("schizzo.png");
    fs::write(&schizzo, b"non e' davvero un png").unwrap();

    let mut agente = FintoAgente::nuovo();
    let voce = archivia(dir.path(), "Il pugnale ha questa forma.", &mut agente, Some("armi/pugnale"), &[schizzo.clone()]).unwrap();
    assert_eq!(voce.allegati, ["allegati/schizzo.png"]);
    assert!(voce.risposta.contains("Allegati ricevuti: 1."));
    assert_eq!(fs::read(dir.path().join("allegati/schizzo.png")).unwrap(), b"non e' davvero un png");

    // Le istruzioni per l'agente indicano il file e chiedono di aprirlo.
    let progetto = carica_progetto(dir.path()).unwrap();
    let copia = dir.path().join("allegati/schizzo.png");
    let testo = pagine_motore::prompt::archivia(&RichiestaArchivia {
        messaggio: "Il pugnale ha questa forma.",
        progetto: &progetto,
        storia: &[],
        pagina_aperta: Some("armi/pugnale"),
        allegati: &[copia.clone()],
        contesto: Default::default(),
    });
    assert!(testo.contains(&copia.display().to_string()));
    assert!(testo.contains("Aprili con lo strumento Read"));
}

#[test]
fn due_allegati_diversi_con_lo_stesso_nome_non_si_sovrascrivono() {
    let dir = nuovo_progetto(&PAGINE_BASE);
    let uno = TempDir::new().unwrap();
    let due = TempDir::new().unwrap();
    fs::write(uno.path().join("nota.txt"), "prima").unwrap();
    fs::write(due.path().join("nota.txt"), "seconda").unwrap();

    let mut agente = FintoAgente::nuovo();
    let a = archivia(dir.path(), "generale/note: uno", &mut agente, None, &[uno.path().join("nota.txt")]).unwrap();
    let b = archivia(dir.path(), "generale/note: due", &mut agente, None, &[due.path().join("nota.txt")]).unwrap();
    // Lo stesso file allegato due volte non crea una seconda copia.
    let c = archivia(dir.path(), "generale/note: tre", &mut agente, None, &[uno.path().join("nota.txt")]).unwrap();
    assert_eq!(a.allegati, ["allegati/nota.txt"]);
    assert_eq!(b.allegati, ["allegati/nota-2.txt"]);
    assert_eq!(c.allegati, ["allegati/nota.txt"]);
    assert_eq!(fs::read_to_string(dir.path().join("allegati/nota.txt")).unwrap(), "prima");
    assert_eq!(fs::read_to_string(dir.path().join("allegati/nota-2.txt")).unwrap(), "seconda");
}

#[test]
fn un_messaggio_con_solo_allegati_e_valido_uno_vuoto_no() {
    let dir = nuovo_progetto(&PAGINE_BASE);
    let fuori = TempDir::new().unwrap();
    fs::write(fuori.path().join("mappa.txt"), "x").unwrap();
    let mut agente = FintoAgente::nuovo();
    assert!(archivia(dir.path(), "   ", &mut agente, None, &[]).is_err());
    let voce = archivia(dir.path(), "  ", &mut agente, None, &[fuori.path().join("mappa.txt")]).unwrap();
    assert_eq!(voce.messaggio, "Guarda gli allegati.");
    assert!(archivia(dir.path(), "x", &mut agente, None, &[fuori.path().join("assente.txt")]).is_err());
}

// ---------------------------------------------------------------- avanzamento della build

#[test]
fn la_build_racconta_ogni_passo_nell_ordine() {
    let dir = nuovo_progetto(&[("armi/pugnale.md", "Il pugnale è rapido."), ("effetti/veleno.md", "?? Quanto dura?")]);
    let mut agente = FintoAgente::nuovo();
    let mut eventi = Vec::new();
    build(dir.path(), &mut agente, true, &mut |e| eventi.push(e)).unwrap();

    assert_eq!(eventi[0], Evento::Piano { pagine: vec!["armi/pugnale".to_string(), "effetti/veleno".to_string()] });
    let del_pugnale: Vec<Passo> = eventi
        .iter()
        .filter_map(|e| match e {
            Evento::Passo { indice: 0, passo, .. } => Some(*passo),
            _ => None,
        })
        .collect();
    assert_eq!(del_pugnale, [Passo::Lettura, Passo::Riepilogo, Passo::Codice, Passo::ScritturaControlli, Passo::Controlli]);
    assert!(eventi.contains(&Evento::Fatta { indice: 0, pagina: "armi/pugnale".to_string(), esito: EsitoBreve::Costruita }));
    // La pagina con una domanda si ferma dopo il riepilogo.
    assert!(eventi.contains(&Evento::Fatta { indice: 1, pagina: "effetti/veleno".to_string(), esito: EsitoBreve::Domande }));
    assert!(!eventi.iter().any(|e| matches!(e, Evento::Passo { indice: 1, passo: Passo::Codice, .. })));
}

#[test]
fn una_pagina_che_fallisce_racconta_i_tre_tentativi() {
    let dir = nuovo_progetto(&[("armi/pugnale.md", "Il pugnale è rapido.\nFALLISCE")]);
    let mut agente = FintoAgente::nuovo();
    let mut eventi = Vec::new();
    build(dir.path(), &mut agente, true, &mut |e| eventi.push(e)).unwrap();
    let tentativi: Vec<u32> = eventi
        .iter()
        .filter_map(|e| match e {
            Evento::Passo { passo: Passo::Codice, tentativo, .. } => Some(*tentativo),
            _ => None,
        })
        .collect();
    assert_eq!(tentativi, [1, 2, 3]);
    assert!(eventi.contains(&Evento::Fatta { indice: 0, pagina: "armi/pugnale".to_string(), esito: EsitoBreve::Fallita }));
    assert_eq!(Passo::Codice.descrizione(2), "L'agente corregge il codice (tentativo 2 di 3)");
}

// ---------------------------------------------------------------- interruzione

#[test]
fn interrompere_la_build_toglie_il_lavoro_a_meta_e_tiene_quello_finito() {
    let dir = nuovo_progetto(&PAGINE_BASE);
    let interruttore = Interruttore::nuovo();
    // L'interruzione arriva mentre si scrive la seconda pagina, il veleno.
    let mut agente = FintoAgente { guasto: Some(("effetti/veleno".to_string(), Guasto::Interruzione)), ..Default::default() };
    let mut eventi = Vec::new();
    let resoconto = build_interrompibile(dir.path(), &mut agente, true, &mut |e| eventi.push(e), Some(&interruttore), None).unwrap();

    assert!(resoconto.interrotta);
    assert_eq!(costruite(&resoconto), ["armi/pugnale"]);
    assert_eq!(eventi.last(), Some(&Evento::Interrotta));
    // La prima pagina resta costruita; della seconda non resta nulla; la terza non è stata toccata.
    assert!(dir.path().join("build/armi_pugnale.txt").exists());
    assert!(!dir.path().join("build/effetti_veleno.txt").exists());
    assert!(!dir.path().join("build/personaggi_protagonista.txt").exists());
    let blocco = leggi_blocco(dir.path()).unwrap();
    assert!(blocco.pagine.contains_key("armi/pugnale"));
    assert!(!blocco.pagine.contains_key("effetti/veleno"));

    // Riprendendo, si costruisce solo ciò che mancava.
    let (dopo, chiamate) = costruisci(dir.path(), true);
    assert!(!dopo.interrotta);
    assert_eq!(chiamate.scrivi, ["effetti/veleno", "personaggi/protagonista"]);
}

#[test]
fn una_build_interrotta_prima_di_cominciare_non_tocca_nulla() {
    let dir = nuovo_progetto(&PAGINE_BASE);
    let interruttore = Interruttore::nuovo();
    interruttore.interrompi();
    let chiamate = Arc::new(Mutex::new(Chiamate::default()));
    let mut agente = FintoAgente { chiamate: chiamate.clone(), ..Default::default() };
    let resoconto = build_interrompibile(dir.path(), &mut agente, true, &mut |_| {}, Some(&interruttore), None).unwrap();
    assert!(resoconto.interrotta);
    assert!(resoconto.pagine.is_empty());
    assert_eq!(*chiamate.lock().unwrap(), Chiamate::default());
}

#[test]
fn se_un_agente_si_guasta_il_suo_lavoro_a_meta_non_resta_nella_build() {
    let dir = nuovo_progetto(&PAGINE_BASE);
    costruisci(dir.path(), true);
    let pugnale_prima = codice(dir.path(), "armi_pugnale.txt");

    scrivi(dir.path(), "pagine/armi/pugnale.md", "Il pugnale è rapido e pesante.\nvalore danno 2");
    let mut agente = FintoAgente { guasto: Some(("armi/pugnale".to_string(), Guasto::Errore)), ..Default::default() };
    let errore = build(dir.path(), &mut agente, true, &mut |_| {}).unwrap_err();
    assert!(errore.0.contains("guastato"));
    // Il codice del pugnale è quello di prima, non la versione scritta a metà.
    assert_eq!(codice(dir.path(), "armi_pugnale.txt"), pugnale_prima);
}

// ---------------------------------------------------------------- struttura del codice prodotto

#[test]
fn la_struttura_dice_quale_pagina_ha_prodotto_ogni_file() {
    let dir = nuovo_progetto(&PAGINE_BASE);
    let vuota = struttura_build(dir.path()).unwrap();
    assert!(!vuota.esiste);
    assert!(vuota.file.is_empty());

    costruisci(dir.path(), true);
    fs::write(dir.path().join("build/appunti.txt"), "scritto a mano").unwrap();
    let struttura = struttura_build(dir.path()).unwrap();
    assert!(struttura.esiste);
    let origine = |percorso: &str| struttura.file.iter().find(|f| f.percorso == percorso).map(|f| f.origine.clone()).unwrap();
    assert_eq!(origine("armi_pugnale.txt"), Origine::Pagina("armi/pugnale".to_string()));
    assert_eq!(origine("controlli/armi_pugnale.txt"), Origine::Controllo("armi/pugnale".to_string()));
    assert_eq!(origine("valori.json"), Origine::Motore);
    assert_eq!(origine("appunti.txt"), Origine::Altro);
    // I file sono in ordine, e ognuno ha la sua dimensione.
    let percorsi: Vec<&str> = struttura.file.iter().map(|f| f.percorso.as_str()).collect();
    let mut ordinati = percorsi.clone();
    ordinati.sort();
    assert_eq!(percorsi, ordinati);
    assert!(struttura.file.iter().all(|f| f.dimensione > 0));
}

#[test]
fn un_file_del_codice_prodotto_si_puo_leggere_ma_non_si_esce_dalla_build() {
    let dir = nuovo_progetto(&PAGINE_BASE);
    costruisci(dir.path(), true);
    assert!(leggi_file_build(dir.path(), "armi_pugnale.txt").unwrap().contains("pagina: armi/pugnale"));
    assert!(leggi_file_build(dir.path(), "../progetto.json").is_err());
    assert!(leggi_file_build(dir.path(), "controlli/../../progetto.json").is_err());
    assert!(leggi_file_build(dir.path(), "non-esiste.txt").is_err());
}

// ---------------------------------------------------------------- documenti

#[test]
fn un_documento_non_viene_costruito() {
    let dir = nuovo_progetto(&[("armi/pugnale.md", "Il pugnale è rapido."), ("progetto/visione.md", "Un gioco di sopravvivenza.")]);
    imposta_documento(dir.path(), "progetto/visione", true).unwrap();

    let progetto = carica_progetto(dir.path()).unwrap();
    let blocco = leggi_blocco(dir.path()).unwrap();
    assert_eq!(piano(&progetto, &blocco), ["armi/pugnale"]);
    assert_eq!(stato_pagina(progetto.pagina("progetto/visione").unwrap(), &blocco).0, Stato::Documento);

    let (resoconto, chiamate) = costruisci(dir.path(), true);
    assert_eq!(costruite(&resoconto), ["armi/pugnale"]);
    assert_eq!(chiamate.capisci, ["armi/pugnale"]);
    assert!(!dir.path().join("build/progetto_visione.txt").exists());
}

#[test]
fn una_pagina_che_diventa_documento_perde_il_suo_codice_e_puo_tornare_indietro() {
    let dir = nuovo_progetto(&[("armi/pugnale.md", "Il pugnale è rapido."), ("progetto/visione.md", "Un gioco di sopravvivenza.")]);
    costruisci(dir.path(), true);
    assert!(dir.path().join("build/progetto_visione.txt").exists());

    imposta_documento(dir.path(), "progetto/visione", true).unwrap();
    let (resoconto, chiamate) = costruisci(dir.path(), true);
    assert_eq!(resoconto.rimosse, ["progetto/visione"]);
    assert!(chiamate.scrivi.is_empty());
    assert!(!dir.path().join("build/progetto_visione.txt").exists());
    assert!(dir.path().join("build/armi_pugnale.txt").exists());

    // Tornando pagina normale, viene costruita di nuovo.
    imposta_documento(dir.path(), "progetto/visione", false).unwrap();
    let (di_nuovo, _) = costruisci(dir.path(), true);
    assert_eq!(costruite(&di_nuovo), ["progetto/visione"]);
}

// ---------------------------------------------------------------- una pagina sola

#[test]
fn si_puo_costruire_una_pagina_sola() {
    let dir = nuovo_progetto(&PAGINE_BASE);
    let chiamate = Arc::new(Mutex::new(Chiamate::default()));
    let mut agente = FintoAgente { chiamate: chiamate.clone(), ..Default::default() };
    let resoconto = build_interrompibile(dir.path(), &mut agente, true, &mut |_| {}, None, Some("effetti/veleno")).unwrap();
    assert_eq!(costruite(&resoconto), ["effetti/veleno"]);
    assert_eq!(chiamate.lock().unwrap().scrivi, ["effetti/veleno"]);

    // Le altre restano da costruire.
    let progetto = carica_progetto(dir.path()).unwrap();
    let blocco = leggi_blocco(dir.path()).unwrap();
    assert_eq!(piano(&progetto, &blocco), ["armi/pugnale", "personaggi/protagonista"]);
}

// ---------------------------------------------------------------- file rimasti da una build chiusa a metà

#[test]
fn i_file_rimasti_da_una_build_chiusa_a_meta_tornano_alla_loro_pagina() {
    let dir = nuovo_progetto(&[("armi/pugnale.md", "Il pugnale è rapido.")]);
    costruisci(dir.path(), true);
    // Come se l'app fosse stata chiusa a metà: il codice c'è, ma il motore non ricorda di chi è.
    fs::remove_file(dir.path().join(".pagine/blocco.json")).unwrap();

    costruisci(dir.path(), true);
    let blocco = leggi_blocco(dir.path()).unwrap();
    assert_eq!(blocco.pagine["armi/pugnale"].file, ["armi_pugnale.txt"]);

    // Così, cancellando la pagina, il suo codice sparisce davvero.
    fs::remove_file(dir.path().join("pagine/armi/pugnale.md")).unwrap();
    costruisci(dir.path(), true);
    assert!(!dir.path().join("build/armi_pugnale.txt").exists());
}

// ---------------------------------------------------------------- rispondere mentre la build lavora

#[test]
fn una_risposta_data_durante_la_build_fa_riprendere_la_pagina_nella_stessa_build() {
    let dir = nuovo_progetto(&[
        ("armi/pugnale.md", "Il pugnale è rapido.\n?? Quanto è rapido?"),
        ("effetti/veleno.md", "Il veleno toglie vita nel tempo."),
    ]);
    let radice = dir.path().to_path_buf();
    let mut agente = FintoAgente::nuovo();
    let mut eventi = Vec::new();
    let resoconto = build(dir.path(), &mut agente, true, &mut |evento| {
        // Appena il pugnale si ferma per la domanda, la persona risponde: la build sta ancora lavorando.
        if let Evento::Fatta { pagina, esito: EsitoBreve::Domande, .. } = &evento {
            rispondi_alle_domande(&radice, pagina, &[("Quanto è rapido?".to_string(), "Tre colpi al secondo.".to_string())]).unwrap();
        }
        eventi.push(evento);
    })
    .unwrap();

    // Tutte e due le pagine sono costruite in una build sola, e il pugnale compare una volta.
    assert_eq!(costruite(&resoconto), ["effetti/veleno", "armi/pugnale"]);
    assert_eq!(resoconto.pagine.len(), 2);
    assert!(eventi.contains(&Evento::Aggiunte { pagine: vec!["armi/pugnale".to_string()] }));
    // La pagina ripresa ha un posto nuovo in fondo all'elenco: il terzo.
    assert!(eventi.contains(&Evento::Fatta { indice: 2, pagina: "armi/pugnale".to_string(), esito: EsitoBreve::Costruita }));
    assert!(dir.path().join("build/armi_pugnale.txt").exists());
}

#[test]
fn una_conferma_data_durante_la_build_fa_riprendere_la_pagina() {
    let dir = nuovo_progetto(&[("armi/pugnale.md", "Il pugnale è rapido."), ("effetti/veleno.md", "Il veleno toglie vita nel tempo.")]);
    let radice = dir.path().to_path_buf();
    let mut agente = FintoAgente::nuovo();
    let mut confermate = 0;
    // Senza conferma automatica: la persona conferma solo il pugnale, mentre la build lavora.
    let resoconto = build(dir.path(), &mut agente, false, &mut |evento| {
        if let Evento::Fatta { pagina, esito: EsitoBreve::DaConfermare, .. } = &evento {
            if pagina == "armi/pugnale" {
                conferma(&radice, pagina).unwrap();
                confermate += 1;
            }
        }
    })
    .unwrap();
    assert_eq!(confermate, 1);
    assert_eq!(costruite(&resoconto), ["armi/pugnale"]);
    // Il veleno, che nessuno ha confermato, resta in attesa e non viene riprovato all'infinito.
    assert!(resoconto.pagine.iter().any(|p| p.id == "effetti/veleno" && matches!(p.esito, EsitoPagina::DaConfermare { .. })));
}

#[test]
fn senza_risposte_la_build_finisce_dopo_un_giro_solo() {
    let dir = nuovo_progetto(&[("armi/pugnale.md", "Il pugnale è rapido.\n?? Quanto è rapido?"), ("effetti/veleno.md", "FALLISCE")]);
    let chiamate = Arc::new(Mutex::new(Chiamate::default()));
    let mut agente = FintoAgente { chiamate: chiamate.clone(), ..Default::default() };
    let mut eventi = Vec::new();
    build(dir.path(), &mut agente, true, &mut |e| eventi.push(e)).unwrap();
    // Né la pagina con la domanda né quella che fallisce vengono riprovate.
    assert!(!eventi.iter().any(|e| matches!(e, Evento::Aggiunte { .. })));
    assert_eq!(chiamate.lock().unwrap().capisci, ["armi/pugnale", "effetti/veleno"]);
    assert_eq!(chiamate.lock().unwrap().scrivi.len(), 3);
}

// ---------------------------------------------------------------- il coordinatore

#[test]
fn prima_delle_pagine_il_coordinatore_legge_tutto_e_ogni_agente_riceve_la_sua_guida() {
    let dir = nuovo_progetto(&[
        ("progetto/visione.md", "Un gioco di lame e veleni."),
        ("armi/pugnale.md", "Il pugnale è rapido."),
        ("effetti/veleno.md", "Il veleno toglie vita nel tempo."),
    ]);
    imposta_documento(dir.path(), "progetto/visione", true).unwrap();
    let chiamate = Arc::new(Mutex::new(Chiamate::default()));
    let mut agente = FintoAgente { chiamate: chiamate.clone(), ..Default::default() };
    let mut eventi = Vec::new();
    build(dir.path(), &mut agente, true, &mut |e| eventi.push(e)).unwrap();

    // Il coordinatore lavora una volta, dopo il piano e prima di ogni pagina.
    let dove = |cercato: &dyn Fn(&Evento) -> bool| eventi.iter().position(|e| cercato(e)).unwrap();
    assert!(dove(&|e| *e == Evento::Coordinamento) < dove(&|e| matches!(e, Evento::Passo { .. })));
    assert!(eventi.contains(&Evento::GuidaPronta));
    let viste = chiamate.lock().unwrap().clone();
    assert_eq!(viste.coordina, 1);
    // La guida nasce da tutto il progetto, documenti compresi, e arriva a chi scrive il codice.
    let guida = leggi_guida(dir.path()).unwrap().unwrap();
    assert!(guida.testo.contains("progetto/visione (documento)"));
    assert!(guida.testo.contains("effetti/veleno"));
    assert_eq!(viste.guide, [guida.testo.clone(), guida.testo.clone()]);
}

#[test]
fn la_guida_si_rifa_solo_quando_il_progetto_cambia() {
    let dir = nuovo_progetto(&[("armi/pugnale.md", "Il pugnale è rapido."), ("progetto/visione.md", "Un gioco di lame.")]);
    imposta_documento(dir.path(), "progetto/visione", true).unwrap();
    let chiamate = Arc::new(Mutex::new(Chiamate::default()));
    let costruisci = || {
        let mut agente = FintoAgente { chiamate: chiamate.clone(), ..Default::default() };
        build(dir.path(), &mut agente, true, &mut |_| {}).unwrap();
        chiamate.lock().unwrap().coordina
    };
    assert_eq!(costruisci(), 1);
    // Niente da costruire: il coordinatore non lavora.
    assert_eq!(costruisci(), 1);
    // Cambia solo un documento: nessuna pagina va ricostruita, quindi il coordinatore aspetta.
    scrivi(dir.path(), "pagine/progetto/visione.md", "Un gioco di lame e veleni.");
    assert_eq!(costruisci(), 1);
    // Alla prossima pagina da costruire la guida viene rifatta, perché il progetto è cambiato.
    scrivi(dir.path(), "pagine/armi/pugnale.md", "Il pugnale è rapido e leggero.");
    assert_eq!(costruisci(), 2);
}

#[test]
fn interrompere_durante_il_coordinatore_ferma_la_build_senza_costruire_nulla() {
    let dir = nuovo_progetto(&[("armi/pugnale.md", "Il pugnale è rapido.")]);
    let interruttore = Interruttore::nuovo();
    let chiamate = Arc::new(Mutex::new(Chiamate::default()));
    let mut agente = FintoAgente { chiamate: chiamate.clone(), ..Default::default() };
    let ferma = interruttore.clone();
    let resoconto = build_interrompibile(
        dir.path(),
        &mut agente,
        true,
        &mut |e| {
            if e == Evento::Coordinamento {
                ferma.interrompi();
            }
        },
        Some(&interruttore),
        None,
    )
    .unwrap();
    assert!(resoconto.interrotta);
    assert!(chiamate.lock().unwrap().scrivi.is_empty());
    assert!(leggi_guida(dir.path()).unwrap().is_none());
}

// ---------------------------------------------------------------- il gioco intero

fn progetto_con_insieme(pagine: &[(&str, &str)]) -> TempDir {
    let dir = nuovo_progetto(pagine);
    scrivi(dir.path(), "progetto.json", r#"{ "nome": "prova", "motore": "prova", "insieme": true, "agente": { "tipo": "finto" } }"#);
    dir
}

#[test]
fn a_pagine_costruite_il_coordinatore_mette_insieme_il_gioco() {
    let dir = progetto_con_insieme(&PAGINE_BASE);
    scrivi(dir.path(), "pagine/progetto/visione.md", "Un gioco di lame e veleni.");
    imposta_documento(dir.path(), "progetto/visione", true).unwrap();
    let mut agente = FintoAgente::nuovo();
    let mut eventi = Vec::new();
    let resoconto = build(dir.path(), &mut agente, true, &mut |e| eventi.push(e)).unwrap();

    // Il lavoro finale viene dopo tutte le pagine, nella stessa build.
    assert_eq!(costruite(&resoconto).last().map(String::as_str), Some(ID_INSIEME));
    assert_eq!(costruite(&resoconto).len(), 4);
    assert!(eventi.contains(&Evento::Aggiunte { pagine: vec![ID_INSIEME.to_string()] }));
    // Il coordinatore riceve tutto: documenti, pagine con il loro modulo, e tutte le relazioni.
    let scritto = codice(dir.path(), "coordinatore_insieme.txt");
    assert!(scritto.contains("Un gioco di lame e veleni."));
    assert!(scritto.contains("## armi/pugnale (modulo `armi_pugnale`)"));
    // Il suo codice è protetto come quello di una pagina, e una build a vuoto non lo tocca.
    let blocco = leggi_blocco(dir.path()).unwrap();
    assert!(blocco.pagine[ID_INSIEME].file.contains(&"coordinatore_insieme.txt".to_string()));
    let (seconda, chiamate) = costruisci(dir.path(), true);
    assert!(seconda.pagine.is_empty() && seconda.rimosse.is_empty());
    assert!(chiamate.scrivi.is_empty());
    assert!(dir.path().join("build/coordinatore_insieme.txt").exists());

    // Anche quando resta da fare solo il gioco intero, la guida rifatta vale per il progetto vero.
    scrivi(dir.path(), "pagine/progetto/visione.md", "Un gioco di lame, veleni e lupi.");
    let (terza, _) = costruisci(dir.path(), true);
    assert_eq!(costruite(&terza), [ID_INSIEME]);
    let guida = leggi_guida(dir.path()).unwrap().unwrap();
    assert_eq!(guida.impronta, pagine_motore::guida::impronta_progetto(&carica_progetto(dir.path()).unwrap()));
    assert!(!guida.testo.contains(ID_INSIEME));
}

#[test]
fn il_gioco_si_rimette_insieme_quando_cambia_qualcosa_e_solo_a_pagine_tutte_costruite() {
    let dir = progetto_con_insieme(&[("armi/pugnale.md", "Il pugnale è rapido."), ("effetti/veleno.md", "Il veleno.\n?? Quanto dura?")]);
    // Una pagina ha una domanda aperta: il gioco non si mette insieme.
    let (prima, _) = costruisci(dir.path(), true);
    assert_eq!(costruite(&prima), ["armi/pugnale"]);
    // Risposta data: si costruisce la pagina e poi il gioco.
    rispondi_alle_domande(dir.path(), "effetti/veleno", &[("Quanto dura?".to_string(), "Poco.".to_string())]).unwrap();
    let (seconda, _) = costruisci(dir.path(), true);
    assert_eq!(costruite(&seconda), ["effetti/veleno", ID_INSIEME]);
    // Cambia una pagina: si ricostruisce lei, e il gioco si rimette insieme.
    scrivi(dir.path(), "pagine/armi/pugnale.md", "Il pugnale è rapido e leggero.");
    let (terza, chiamate) = costruisci(dir.path(), true);
    assert_eq!(costruite(&terza), ["armi/pugnale", ID_INSIEME]);
    assert_eq!(chiamate.scrivi, ["armi/pugnale", ID_INSIEME]);
    // Costruire una pagina sola non mette insieme il gioco.
    scrivi(dir.path(), "pagine/armi/pugnale.md", "Il pugnale è rapido, leggero e corto.");
    let mut agente = FintoAgente::nuovo();
    let sola = build_interrompibile(dir.path(), &mut agente, true, &mut |_| {}, None, Some("armi/pugnale")).unwrap();
    assert_eq!(costruite(&sola), ["armi/pugnale"]);
}

// ---------------------------------------------------------------- parlare con le pagine e con il coordinatore

#[test]
fn nella_chat_di_una_pagina_si_puo_chiedere_della_build_e_del_codice_senza_scrivere_nulla() {
    let dir = nuovo_progetto(&PAGINE_BASE);
    costruisci(dir.path(), true);
    let prima = fs::read_to_string(dir.path().join("pagine/armi/pugnale.md")).unwrap();
    let mut agente = FintoAgente::nuovo();
    let voce = archivia(dir.path(), "?Com'è fatto il codice?", &mut agente, Some("armi/pugnale"), &[]).unwrap();
    // Chi risponde conosce lo stato della pagina e i suoi file.
    assert!(voce.risposta.contains("stato costruita"), "{}", voce.risposta);
    assert!(voce.risposta.contains("armi_pugnale.txt"));
    // Una domanda non scrive nelle pagine.
    assert!(voce.modifiche.is_empty());
    assert_eq!(fs::read_to_string(dir.path().join("pagine/armi/pugnale.md")).unwrap(), prima);
}

#[test]
fn il_coordinatore_gira_la_domanda_alla_pagina_responsabile_e_riporta_la_risposta() {
    let dir = nuovo_progetto(&PAGINE_BASE);
    costruisci(dir.path(), true);
    let mut agente = FintoAgente::nuovo();
    let voce = archivia(dir.path(), "?effetti/veleno: quanto dura?", &mut agente, None, &[]).unwrap();
    assert_eq!(voce.girate.len(), 1);
    assert_eq!(voce.girate[0].pagina, "effetti/veleno");
    assert_eq!(voce.girate[0].domanda, "quanto dura?");
    assert!(voce.girate[0].risposta.contains("Risposta di effetti/veleno"));
    assert!(voce.girate[0].risposta.contains("effetti_veleno.txt"));
    assert!(voce.modifiche.is_empty());
    // La conversazione resta quella del coordinatore, e la girata si ritrova rileggendo la storia.
    let storia = leggi_storia(dir.path()).unwrap();
    assert_eq!(storia.last().unwrap().pagina, None);
    assert_eq!(storia.last().unwrap().girate, voce.girate);
    // Una pagina che non esiste non blocca nulla.
    let voce = archivia(dir.path(), "?armi/ascia: esiste?", &mut agente, None, &[]).unwrap();
    assert!(voce.girate[0].risposta.contains("non esiste"));
    // Alle domande sull'insieme risponde il coordinatore, che vede lo stato di tutte le pagine.
    let voce = archivia(dir.path(), "?A che punto siamo?", &mut agente, None, &[]).unwrap();
    assert!(voce.girate.is_empty());
    assert!(voce.risposta.contains("Risposta del coordinatore") && voce.risposta.contains("pagine 3"));
}

#[test]
fn chi_parla_con_una_pagina_riceve_stato_codice_e_guida() {
    let dir = nuovo_progetto(&PAGINE_BASE);
    costruisci(dir.path(), true);
    let progetto = carica_progetto(dir.path()).unwrap();
    let mut visto = String::new();
    struct Spia<'a>(&'a mut String);
    impl pagine_motore::agenti::Agente for Spia<'_> {
        fn nome(&self) -> String {
            "spia".to_string()
        }
        fn capisci(&mut self, _: &pagine_motore::agenti::RichiestaCapisci) -> pagine_motore::Esito<pagine_motore::agenti::RispostaCapisci> {
            unreachable!()
        }
        fn coordina(&mut self, _: &pagine_motore::agenti::RichiestaCoordina) -> pagine_motore::Esito<String> {
            unreachable!()
        }
        fn pulisci(&mut self, _: &pagine_motore::agenti::RichiestaPulizia) -> pagine_motore::Esito<()> {
            unreachable!()
        }
        fn scrivi(&mut self, _: &pagine_motore::agenti::RichiestaLavoro) -> pagine_motore::Esito<()> {
            unreachable!()
        }
        fn controlla(&mut self, _: &pagine_motore::agenti::RichiestaLavoro) -> pagine_motore::Esito<()> {
            unreachable!()
        }
        fn archivia(&mut self, r: &RichiestaArchivia) -> pagine_motore::Esito<pagine_motore::agenti::RispostaArchivia> {
            *self.0 = pagine_motore::prompt::archivia(r);
            Ok(Default::default())
        }
        fn genera_roadmap(&mut self, _: &pagine_motore::agenti::RichiestaRoadmap) -> pagine_motore::Esito<pagine_motore::agenti::RispostaRoadmap> {
            unreachable!()
        }
        fn lavora_su_codice(&mut self, _: &pagine_motore::agenti::RichiestaCodice) -> pagine_motore::Esito<pagine_motore::agenti::RispostaCodice> {
            unreachable!()
        }
        fn sincronizza_spec(&mut self, _: &pagine_motore::agenti::RichiestaSync) -> pagine_motore::Esito<pagine_motore::agenti::RispostaSync> {
            unreachable!()
        }
        fn analizza_codice(&mut self, _: &pagine_motore::agenti::RichiestaAnalisiCodice) -> pagine_motore::Esito<pagine_motore::agenti::RispostaAnalisiCodice> {
            unreachable!()
        }
    }
    archivia(dir.path(), "Perché è così?", &mut Spia(&mut visto), Some("armi/pugnale"), &[]).unwrap();
    assert!(visto.contains("Sei il responsabile della pagina \"armi/pugnale\""));
    assert!(visto.contains("- Stato: costruita"));
    assert!(visto.contains("armi_pugnale.txt"));
    assert!(visto.contains("Guida finta."));
    archivia(dir.path(), "A che punto siamo?", &mut Spia(&mut visto), None, &[]).unwrap();
    assert!(visto.contains("Sei il coordinatore"));
    assert!(visto.contains("- effetti/veleno: costruita"));
    assert_eq!(progetto.pagine.len(), 3);
}

// ---------------------------------------------------------------- togliere qualcosa da tutto il progetto

#[test]
fn togliere_una_cosa_riscrive_le_pagine_elimina_quelle_inutili_e_si_puo_annullare() {
    let dir = nuovo_progetto(&PAGINE_BASE);
    let mut agente = FintoAgente::nuovo();
    let pugnale = "pagine/armi/pugnale.md";
    scrivi(dir.path(), pugnale, "Il pugnale è rapido.\nIl terzo colpo avvelena.");
    // Il coordinatore toglie il veleno da tutto: riscrive il pugnale, elimina la pagina e la relazione.
    let messaggio = "=armi/pugnale: Il pugnale è rapido.\n-effetti/veleno\n-relazioni/armi-effetti";
    let voce = archivia(dir.path(), messaggio, &mut agente, None, &[]).unwrap();
    let azioni: Vec<&str> = voce.modifiche.iter().map(|m| m.azione.as_str()).collect();
    assert_eq!(azioni, ["riscritta", "eliminata", "eliminata"]);
    // La pagina riscritta non porta più traccia di ciò che è stato tolto, e si vede cosa è sparito.
    assert_eq!(fs::read_to_string(dir.path().join(pugnale)).unwrap().trim(), "Il pugnale è rapido.");
    assert_eq!(voce.modifiche[0].aggiunta, "− Il terzo colpo avvelena.");
    assert!(!dir.path().join("pagine/effetti/veleno.md").exists());
    assert!(!dir.path().join("pagine/relazioni/armi-effetti.md").exists());
    // Resta da ripulire il codice: se ne ricorda la prossima build.
    let ritocchi = pagine_motore::chat::leggi_ritocchi(dir.path()).unwrap();
    assert_eq!(ritocchi.len(), 1);
    assert_eq!(ritocchi[0].pagine, ["armi/pugnale", "effetti/veleno", "relazioni/armi-effetti"]);

    // Annullare rimette tutto com'era, pagine eliminate comprese, e non c'è più nulla da ripulire.
    annulla(dir.path(), &voce.id).unwrap();
    assert!(fs::read_to_string(dir.path().join(pugnale)).unwrap().contains("Il terzo colpo avvelena."));
    assert!(dir.path().join("pagine/effetti/veleno.md").exists());
    assert!(dir.path().join("pagine/relazioni/armi-effetti.md").exists());
    assert!(pagine_motore::chat::leggi_ritocchi(dir.path()).unwrap().is_empty());
}

#[test]
fn dopo_un_ritocco_la_build_ripulisce_il_codice_di_tutto_il_progetto_una_volta_sola() {
    let dir = nuovo_progetto(&PAGINE_BASE);
    costruisci(dir.path(), true);
    let mut agente = FintoAgente::nuovo();
    archivia(dir.path(), "-effetti/veleno\n-relazioni/armi-effetti", &mut agente, None, &[]).unwrap();

    let chiamate = Arc::new(Mutex::new(Chiamate::default()));
    let mut agente = FintoAgente { chiamate: chiamate.clone(), ..Default::default() };
    let mut eventi = Vec::new();
    let resoconto = build(dir.path(), &mut agente, true, &mut |e| eventi.push(e)).unwrap();
    // La pagina eliminata porta via il suo codice, e la pulizia viene prima di ogni pagina.
    assert_eq!(resoconto.rimosse, ["effetti/veleno"]);
    assert!(!dir.path().join("build/effetti_veleno.txt").exists());
    let dove = |cercato: &dyn Fn(&Evento) -> bool| eventi.iter().position(|e| cercato(e)).unwrap();
    assert!(dove(&|e| *e == Evento::Pulizia) < dove(&|e| matches!(e, Evento::Piano { .. })));
    assert_eq!(chiamate.lock().unwrap().pulisci.len(), 1);
    // Il dominio delle armi era legato alla relazione tolta: viene ricostruito.
    assert_eq!(costruite(&resoconto), ["armi/pugnale"]);
    // Alla build successiva non c'è più nulla da ripulire.
    build(dir.path(), &mut agente, true, &mut |_| {}).unwrap();
    assert_eq!(chiamate.lock().unwrap().pulisci.len(), 1);
}

// ---------------------------------------------------------------- esportare

#[test]
fn il_progetto_si_esporta_in_un_solo_testo_senza_codice() {
    let dir = nuovo_progetto(&PAGINE_BASE);
    costruisci(dir.path(), true);
    let testo = pagine_motore::esporta::esporta(dir.path(), false).unwrap();
    // Ci sono le pagine, raggruppate per dominio, e le relazioni.
    assert!(testo.contains("## Dominio: armi"));
    assert!(testo.contains("### armi/pugnale"));
    assert!(testo.contains("### effetti/veleno"));
    assert!(testo.contains("## Relazioni tra i domini"));
    assert!(testo.contains("### armi ↔ effetti"));
    // Il testo di ogni pagina c'è per intero.
    let progetto = carica_progetto(dir.path()).unwrap();
    for pagina in &progetto.pagine {
        assert!(testo.contains(pagina.testo.trim()), "manca il testo di {}", pagina.id);
    }
    // Non c'è nulla della build.
    assert!(!testo.contains("build") && !testo.contains(".txt"));
    // In inglese cambiano solo i titoli.
    let inglese = pagine_motore::esporta::esporta(dir.path(), true).unwrap();
    assert!(inglese.contains("## Domain: armi") && inglese.contains("### armi/pugnale"));
}
