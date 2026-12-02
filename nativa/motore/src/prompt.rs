//! I testi che il motore manda agli agenti. Tenerli qui, separati dal resto,
//! rende facile rileggerli e migliorarli.

use crate::agenti::{RichiestaArchivia, RichiestaCapisci, RichiestaCoordina, RichiestaLavoro};
use crate::progetto::{Relazione, Valori};
use crate::Esito;

fn elenco(righe: &[String]) -> String {
    righe.iter().map(|r| format!("- {r}")).collect::<Vec<_>>().join("\n")
}

fn blocco_relazioni(relazioni: &[&Relazione]) -> String {
    if relazioni.is_empty() {
        return "Nessuna relazione tocca questo dominio.".to_string();
    }
    relazioni.iter().map(|r| format!("### {}\n{}", r.id, r.testo)).collect::<Vec<_>>().join("\n\n")
}

fn blocco_valori(chiave: &str, valori: &Valori) -> String {
    match valori.get(chiave) {
        Some(suoi) if !suoi.is_empty() => suoi
            .iter()
            .map(|(k, c)| format!("- pagina \"{chiave}\", chiave \"{k}\": {} (ora vale {})", c.etichetta, c.valore))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => "Questa pagina non ha numeri regolabili.".to_string(),
    }
}

fn o_nessuno(voci: &[String], vuoto: &str) -> String {
    if voci.is_empty() {
        vuoto.to_string()
    } else {
        voci.join(", ")
    }
}

pub fn capisci(r: &RichiestaCapisci) -> String {
    let esistenti: Vec<String> =
        r.valori_esistenti.get(r.chiave).map(|c| c.keys().cloned().collect()).unwrap_or_default();
    format!(
        r#"Sei l'assistente di un IDE in cui una persona descrive un software a parole, senza scrivere codice.
Leggi la pagina qui sotto e spiega cosa hai capito. Rispondi SOLO con un oggetto JSON, senza testo prima o dopo.

Forma della risposta:
{{
  "punti": ["..."],
  "valori": [{{"chiave": "...", "etichetta": "...", "valore": 0, "min": 0, "max": 0, "da": "..."}}],
  "domande": ["..."],
  "parti": {{"aspetto": "...", "carattere": "..."}}
}}

Regole:
- "punti": una frase semplice per ogni comportamento che il software deve avere. Ogni frase deve potersi controllare con una prova. Scrivi in italiano semplice, senza termini tecnici, come continuazione di "Ho capito che...".
- "valori": i numeri che la persona vorrà regolare (danno, durata, velocità, soglie), anche quando la pagina li lascia impliciti con parole come "rapido" o "abbastanza". "chiave" è breve, minuscola, con trattini bassi. "valore" è un punto di partenza ragionevole, "min" e "max" i limiti del cursore, "da" è la frase della pagina da cui nasce. Non riproporre queste chiavi, che esistono già: {esistenti}.
- Nei punti non scrivere numeri: nomina il valore con la sua etichetta.
- "domande": solo se una frase è troppo vaga per costruire qualcosa anche scegliendo un valore regolabile, oppure contraddice una relazione. Al massimo tre. Se non servono, lista vuota.
- "parti": ciò che nella pagina riguarda l'aspetto o il carattere e non il comportamento. Stringhe vuote se non c'è nulla.
- Se la pagina ha una parte «Chiarimenti:», lì ci sono le risposte della persona a domande che hai già fatto, ognuna accanto alla sua domanda. Usale come parte della pagina e non rifare le stesse domande.

## Pagina: {id}
{testo}

## Relazioni che toccano il dominio "{dominio}"
{relazioni}
"#,
        esistenti = o_nessuno(&esistenti, "nessuna"),
        id = r.pagina.id,
        testo = r.pagina.testo,
        dominio = r.pagina.dominio,
        relazioni = blocco_relazioni(&r.relazioni),
    )
}

/// Il coordinatore: l'unico agente che vede tutto il progetto.
pub fn coordina(r: &RichiestaCoordina) -> Esito<String> {
    let pagine: Vec<String> = r
        .progetto
        .pagine
        .iter()
        .filter(|p| !p.documento)
        .map(|p| format!("### {} (modulo `{}`)\n{}", p.id, modulo_di(r, &p.id), p.testo))
        .collect();
    let documenti: Vec<String> =
        r.progetto.pagine.iter().filter(|p| p.documento).map(|p| format!("### {}\n{}", p.id, p.testo)).collect();
    let relazioni: Vec<String> = r.progetto.relazioni.iter().map(|x| format!("### {}\n{}", x.id, x.testo)).collect();
    let costruite: Vec<String> = r
        .costruite
        .iter()
        .map(|c| format!("- {} (modulo `{}`): {}", c.id, c.modulo, o_nessuno(&c.file, "nessun file")))
        .collect();
    let mut valori = Vec::new();
    for (pagina, cursori) in r.valori.iter() {
        for (chiave, c) in cursori {
            valori.push(format!("- pagina \"{pagina}\", chiave \"{chiave}\": {} (ora vale {})", c.etichetta, c.valore));
        }
    }
    let o_niente = |voci: Vec<String>, vuoto: &str| if voci.is_empty() { vuoto.to_string() } else { voci.join("\n\n") };
    let precedente = match r.precedente {
        Some(testo) => format!(
            "Questa è la guida che hai scritto la volta scorsa. Dove il progetto non è cambiato, tieni le stesse decisioni e gli stessi nomi: il codice già scritto li usa.\n\n{testo}"
        ),
        None => "Non c'è ancora una guida: è la prima volta.".to_string(),
    };
    Ok(format!(
        r#"Sei il coordinatore di un progetto software descritto a parole. Il progetto è fatto di pagine: ogni pagina diventerà un modulo di codice, scritto da un agente diverso che vede SOLO la sua pagina, le relazioni del suo dominio e la tua guida. Tu sei l'unico che vede tutto.
Il tuo compito è scrivere la guida comune: ciò che ogni agente deve sapere perché i moduli, messi insieme, facciano il software che la persona ha descritto.

Non scrivi codice e non modifichi file. Puoi leggere la cartella corrente (il codice già scritto) e le altre cartelle a cui hai accesso, per decidere con cognizione. Rispondi SOLO con il testo della guida, in Markdown, senza premesse.

## Regole del motore: {motore}
{regole}

## Cosa deve contenere la guida
1. **Il quadro**: in poche righe, cos'è il software e come gira (il ciclo principale, la scena, chi fa cosa). Ricavalo dai documenti e dalle pagine.
2. **Scelte comuni**: le convenzioni che tutti devono seguire (unità di misura, sistema di coordinate, nomi dei tipi condivisi, come si leggono i numeri regolabili, come ci si scambia eventi o dati).
3. **Una sezione per ogni pagina da costruire**, intitolata con il suo indirizzo. Per ognuna: il suo ruolo nel tutto; cosa espone agli altri moduli, con i nomi precisi (tipi, funzioni, eventi); cosa usa degli altri moduli e da quale modulo lo prende; cosa NON deve fare perché è compito di un'altra pagina.
4. **Ordine**: quali moduli hanno senso solo dopo altri.

## Regole
- Non inventare comportamenti che nessuna pagina chiede. Decidi solo ciò che serve a far stare insieme i pezzi.
- Due pagine si parlano solo se una relazione o il testo lo dice. Se due pagine dovrebbero parlarsi ma nulla lo dice, scrivilo in una sezione finale «Punti da chiarire», senza inventare la soluzione.
- I nomi che decidi sono un contratto: chi espone e chi usa leggeranno lo stesso nome. Sii preciso.
- Per le pagine già costruite, leggi il loro codice e descrivi ciò che espongono davvero, senza cambiarlo, a meno che il testo della pagina sia cambiato.
- Sii breve: ogni agente leggerà tutta la guida. Niente spiegazioni generiche.

## Guida precedente
{precedente}

## Pagine già costruite
{costruite}

## Documenti (descrivono il progetto, non diventano codice)
{documenti}

## Pagine da costruire come codice
{pagine}

## Relazioni tra domini
{relazioni}

## Numeri regolabili
{valori}
"#,
        motore = r.profilo.nome(),
        regole = elenco(&r.profilo.regole_scrittura("<modulo>", r.config)?),
        costruite = if costruite.is_empty() { "Nessuna.".to_string() } else { costruite.join("\n") },
        documenti = o_niente(documenti, "Nessun documento."),
        pagine = o_niente(pagine, "Nessuna."),
        relazioni = o_niente(relazioni, "Nessuna."),
        valori = if valori.is_empty() { "Nessuno.".to_string() } else { valori.join("\n") },
    ))
}

/// Il nome del modulo di una pagina: quello già usato se è costruita, altrimenti quello che avrà.
fn modulo_di(r: &RichiestaCoordina, id: &str) -> String {
    r.costruite.iter().find(|c| c.id == id).map(|c| c.modulo.clone()).unwrap_or_else(|| crate::progetto::slug(id))
}

pub fn scrivi(r: &RichiestaLavoro) -> Esito<String> {
    let guida = if r.guida.trim().is_empty() {
        String::new()
    } else {
        format!(
            "\n## Guida del coordinatore\nIl coordinatore ha letto tutto il progetto e ha scritto questa guida per tutti gli agenti. Rispetta le scelte comuni e i nomi che riguardano la tua pagina: gli altri moduli li usano così come sono scritti. Se la guida e la pagina si contraddicono, vale la pagina.\n\n{}\n",
            r.guida.trim()
        )
    };
    let riparazione = if r.errore_precedente.is_empty() {
        String::new()
    } else {
        format!(
            "\n## Tentativo precedente\nIl codice che hai scritto non ha superato i controlli. Correggi il codice, non i controlli.\nRisultato dei controlli:\n{}\n",
            r.errore_precedente
        )
    };
    Ok(format!(
        r#"Sei l'agente che scrive il codice per una pagina di un progetto. Lavori nella cartella corrente, che contiene solo codice generato.
Scrivi il codice che realizza la pagina "{id}". Usa gli strumenti per leggere e scrivere i file. Alla fine rispondi con una riga che elenca i file che hai creato o modificato.

## Regole del motore: {motore}
{regole}

## Regole di lavoro
- Realizza ogni punto dell'elenco "Cosa deve fare". Non aggiungere comportamenti che la pagina non chiede.
- Puoi creare file nuovi e modificare i tuoi: {suoi}.
- Questi file appartengono ad altre pagine. Puoi leggerli e usarli, non modificarli: {altrui}.
- Non creare e non modificare il file dei controlli ({controllo}): lo scrive un altro agente.
- Se ti serve una parte di un altro dominio che non esiste ancora, rispetta la relazione e scrivi il tuo codice in modo che la riceva da fuori.
{riparazione}
## Pagina: {id}
{testo}

## Cosa deve fare (confermato dalla persona)
{punti}

## Numeri regolabili di questa pagina
{valori}

## Relazioni che toccano il dominio "{dominio}"
{relazioni}
{guida}"#,
        id = r.pagina.id,
        motore = r.profilo.nome(),
        regole = elenco(&r.profilo.regole_scrittura(r.modulo, r.config)?),
        suoi = o_nessuno(&r.file_suoi, "ancora nessuno"),
        altrui = o_nessuno(&r.file_altrui, "nessuno"),
        controllo = r.file_controllo,
        testo = r.pagina.testo,
        punti = elenco(&r.riepilogo.punti),
        valori = blocco_valori(&r.riepilogo.chiave, r.valori),
        dominio = r.pagina.dominio,
        relazioni = blocco_relazioni(&r.relazioni),
    ))
}

pub fn controlla(r: &RichiestaLavoro) -> Esito<String> {
    Ok(format!(
        r#"Sei l'agente che controlla il lavoro di un altro agente. Lavori nella cartella corrente, che contiene codice generato.
Scrivi il file {controllo}, che verifica che il codice della pagina "{id}" faccia ciò che la persona ha chiesto.

## Regole del motore: {motore}
{regole}

## Regole di lavoro
- Un controllo per ogni punto dell'elenco, e il nome del controllo è il punto stesso.
- Cosa aspettarsi lo decidi SOLO dai punti qui sotto. Leggi il codice soltanto per sapere come si chiama e come si usa, mai per ricavarne il risultato atteso.
- Se il codice non fa ciò che un punto chiede, il controllo deve fallire: non adattare il controllo al codice.
- Crea o modifica soltanto {controllo}. Non toccare nessun altro file.
- File scritti per questa pagina: {suoi}.

## Cosa deve fare la pagina "{id}"
{punti}

## Numeri regolabili di questa pagina
{valori}
"#,
        controllo = r.file_controllo,
        id = r.pagina.id,
        motore = r.profilo.nome(),
        regole = elenco(&r.profilo.regole_controllo(r.modulo, r.config)?),
        suoi = o_nessuno(&r.file_suoi, "cerca nella cartella"),
        punti = elenco(&r.riepilogo.punti),
        valori = blocco_valori(&r.riepilogo.chiave, r.valori),
    ))
}

/// Gli ultimi scambi della chat, a parole: cosa ha detto la persona e cosa è stato fatto.
fn blocco_conversazione(r: &RichiestaArchivia) -> String {
    if r.storia.is_empty() {
        return "Questo è il primo messaggio.".to_string();
    }
    let mut righe = Vec::new();
    for voce in r.storia {
        righe.push(format!("Persona: {}", voce.messaggio));
        if voce.annullato {
            righe.push("  (la persona ha poi annullato ciò che avevi scritto per questo messaggio)".to_string());
            continue;
        }
        if !voce.risposta.is_empty() {
            righe.push(format!("Tu: {}", voce.risposta));
        }
        for m in &voce.modifiche {
            righe.push(format!("  hai scritto in {}: {}", m.pagina, m.aggiunta));
        }
        for d in &voce.domande {
            righe.push(format!("  hai chiesto: {d}"));
        }
        for g in &voce.girate {
            righe.push(format!("  hai girato a {}: {} — ha risposto: {}", g.pagina, g.domanda, g.risposta));
        }
    }
    righe.join("\n")
}

pub fn archivia(r: &RichiestaArchivia) -> String {
    let aperta = match r.pagina_aperta {
        Some(id) => format!("La persona ha aperta la pagina \"{id}\"."),
        None => "La persona non ha nessuna pagina aperta.".to_string(),
    };
    let conversazione = blocco_conversazione(r);
    let allegati = if r.allegati.is_empty() {
        "Nessun allegato.".to_string()
    } else {
        let elenco: Vec<String> = r.allegati.iter().map(|p| format!("- {}", p.display())).collect();
        format!(
            "La persona ha allegato questi file. Aprili con lo strumento Read prima di rispondere, e usa ciò che contengono per capire cosa scrivere:\n{}",
            elenco.join("\n")
        )
    };
    let albero = if r.progetto.pagine.is_empty() {
        "Il progetto non ha ancora pagine.".to_string()
    } else {
        r.progetto.pagine.iter().map(|p| format!("### {}\n{}", p.id, p.testo)).collect::<Vec<_>>().join("\n\n")
    };
    let relazioni = if r.progetto.relazioni.is_empty() {
        "Nessuna.".to_string()
    } else {
        r.progetto.relazioni.iter().map(|x| format!("### {}\n{}", x.id, x.testo)).collect::<Vec<_>>().join("\n\n")
    };
    let c = &r.contesto;
    let chi = match (r.pagina_aperta, c.girata) {
        (Some(id), true) => format!(
            "Sei il responsabile della pagina \"{id}\" di un progetto software descritto a parole. Il coordinatore del progetto ti gira una domanda della persona che riguarda la tua pagina. Rispondi soltanto: \"modifiche\", \"domande\" e \"inoltra\" restano liste vuote."
        ),
        (Some(id), false) => format!(
            "Sei il responsabile della pagina \"{id}\" in un IDE in cui una persona descrive un software a parole, senza scrivere codice. La persona parla con te di questa pagina e del suo dominio: del testo, di come è stata costruita, del suo codice. Puoi fare due cose: rispondere e ragionare con lei, e scrivere nelle pagine ciò che decide."
        ),
        (None, _) => "Sei il coordinatore di un progetto software che una persona descrive a parole, senza scrivere codice. Sei l'unico che vede tutto il progetto. La persona parla con te: puoi rispondere, scrivere nelle pagine ciò che decide, e girare una domanda alla pagina responsabile quando riguarda i dettagli di quella pagina.".to_string(),
    };
    let regole_di_ruolo = if r.pagina_aperta.is_some() {
        "- \"inoltra\" è sempre una lista vuota: girare le domande è compito del coordinatore.\n- Se la persona parla di qualcosa che riguarda chiaramente un altro dominio, rispondi per ciò che tocca la tua pagina e dille di chiederlo al coordinatore, nella chat generale."
    } else {
        "- Alle domande sull'insieme rispondi tu: a che punto è il progetto, cosa manca, come le parti stanno insieme, cosa dice la guida.\n- Se la domanda riguarda i dettagli di una pagina (il suo comportamento preciso, il suo codice, perché la sua build non riesce), girala al responsabile con \"inoltra\": una voce per pagina, al massimo tre, solo pagine che esistono. \"domanda\" deve capirsi da sola, senza la conversazione. In \"risposta\" di' a chi l'hai girata e, se serve, aggiungi ciò che sai tu.\n- Non girare ciò a cui sai rispondere da solo."
    };
    let scheda = match &c.scheda {
        Some(s) => {
            let mut righe = vec![format!("- Stato: {}", s.stato)];
            if let Some(m) = &s.modulo {
                righe.push(format!("- Modulo: {m}"));
            }
            righe.push(format!("- File di codice (nella cartella corrente): {}", o_nessuno(&s.file, "nessuno, la pagina non è ancora costruita")));
            if let Some(f) = &s.controllo {
                righe.push(format!("- File dei controlli: {f}"));
            }
            if !s.punti.is_empty() {
                righe.push(format!("- Ho capito che:\n{}", s.punti.iter().map(|p| format!("  - {p}")).collect::<Vec<_>>().join("\n")));
            }
            if !s.domande.is_empty() {
                righe.push(format!("- Domande ancora aperte sulla pagina: {}", s.domande.join(" / ")));
            }
            if let Some(e) = &s.errore {
                righe.push(format!("- Ultimo esito dei controlli non riusciti:\n{e}"));
            }
            righe.join("\n")
        }
        None if c.stati.is_empty() => "Nessuna informazione.".to_string(),
        None => c.stati.iter().map(|(id, stato)| format!("- {id}: {stato}")).collect::<Vec<_>>().join("\n"),
    };
    let codice = match &c.dir_build {
        Some(_) => "La cartella corrente contiene il codice prodotto. Puoi leggerla e cercarci dentro; non puoi modificare nulla.",
        None => "Il codice non esiste ancora: nessuna build è stata fatta.",
    };
    let guida = c.guida.as_deref().unwrap_or("Non c'è ancora una guida.");
    format!(
        r#"{chi}
Rispondi SOLO con un oggetto JSON, senza testo prima o dopo.

Forma della risposta:
{{
  "risposta": "ciò che dici alla persona",
  "modifiche": [{{"pagina": "dominio/nome", "testo": "righe da aggiungere"}}],
  "domande": ["..."],
  "inoltra": [{{"pagina": "dominio/nome", "domanda": "..."}}]
}}

Come capire cosa vuole la persona:
- Se fa una domanda o vuole capire (cosa fa, perché, come funziona, a che punto è, cosa non va nella build, com'è fatto il codice): rispondi in "risposta" e non scrivere nulla nelle pagine. Per parlare del codice o della build leggi i file con gli strumenti: non rispondere a memoria e non inventare. Se non trovi la risposta, dillo.
- Se ragiona o chiede un parere («come potrei…», «cosa ne pensi…»): aiutala, proponi alternative concrete. Non scrivere nelle pagine finché non decide.
- Se dichiara o decide qualcosa che il software deve fare: archivialo nelle pagine con "modifiche", e in "risposta" di' in una frase cosa hai scritto e dove.
- "risposta" è in italiano semplice, per una persona che non scrive codice: spiega cosa succede, non come è scritto, a meno che lo chieda. Lunga quanto serve, non di più.
{regole_di_ruolo}

Regole per scrivere nelle pagine:
- Una pagina descrive una cosa sola. L'indirizzo è "dominio/nome", in minuscolo e senza spazi. Domini che esistono già: {domini}.
- Prima di creare una pagina controlla se l'argomento esiste già: in quel caso aggiungi a quella pagina. "testo" contiene solo le righe nuove, mai il testo che c'è già.
- Conserva le parole della persona. Non riformulare, non aggiungere dettagli che non ha detto, non scrivere numeri che non ha dato.
- Se il messaggio tocca più argomenti, dividilo su più pagine.
- Se il messaggio collega due domini (per esempio un'arma che applica un effetto) e la relazione manca, aggiungi una modifica alla pagina "relazioni/<dominio>-<dominio>" che dice a parole come si parlano i due domini.
- Se il messaggio contraddice qualcosa che è già scritto, non scrivere nulla per quella parte: metti la contraddizione in "domande".
- Se non hai niente da chiedere, "domande" è una lista vuota.
- Il messaggio può appoggiarsi a ciò che è stato detto prima: «fallo più veloce», «anche l'altra», una risposta breve a una tua domanda. Usa la conversazione recente per capire di cosa parla.
- Se il messaggio non dice di quale pagina parla e la conversazione non lo chiarisce, vale la pagina aperta. Se parla chiaramente di un'altra cosa, la pagina aperta non conta.
- Se nemmeno così capisci a cosa si riferisce, non scrivere nulla e chiedilo in "domande".

## Conversazione recente
{conversazione}

## Pagina aperta
{aperta}

## Allegati
{allegati}

## Messaggio della persona
{messaggio}

## Pagine che esistono già
{albero}

## Relazioni che esistono già
{relazioni}

## Stato
{scheda}

## Codice
{codice}

## Guida del coordinatore
{guida}
"#,
        domini = o_nessuno(&r.progetto.domini, "nessuno"),
        messaggio = r.messaggio,
    )
}
