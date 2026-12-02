//! L'esportazione: tutto ciò che la persona ha scritto, in un solo testo.
//!
//! Serve a portare il progetto fuori da qui: per leggerlo, o per darlo come guida a un altro modello.
//! Contiene solo le parole: documenti, pagine, relazioni e i numeri regolati. Niente codice, niente stato della build.

use std::path::Path;

use crate::progetto::{assoluto, carica_progetto, leggi_valori, Cursore};
use crate::Esito;

/// Un numero senza zeri inutili: `4` e non `4.0`.
fn numero(n: f64) -> String {
    if n.fract() == 0.0 {
        format!("{n:.0}")
    } else {
        format!("{n}")
    }
}

fn sezione(esito: &mut String, livello: &str, titolo: &str, testo: &str) {
    esito.push_str(&format!("{livello} {titolo}\n\n{}\n\n", testo.trim()));
}

/// Il progetto intero come un solo testo Markdown. `inglese` sceglie la lingua dei titoli:
/// il contenuto resta quello scritto dalla persona.
pub fn esporta(radice: &Path, inglese: bool) -> Esito<String> {
    let radice = assoluto(radice);
    let progetto = carica_progetto(&radice)?;
    let valori = leggi_valori(&radice)?;
    let scegli = |it: &'static str, en: &'static str| if inglese { en } else { it };

    let mut esito = format!("# {}\n\n", progetto.nome());
    esito.push_str(scegli(
        "Questo è un progetto software descritto a parole, senza codice. Ogni sezione è una pagina e ha un indirizzo `dominio/nome`; le pagine sono raggruppate per dominio. I documenti danno il quadro generale; le relazioni dicono come si parlano due domini.\n\n",
        "This is a software project described in plain words, with no code. Each section is a page with an address `domain/name`; pages are grouped by domain. Documents give the big picture; relations say how two domains talk to each other.\n\n",
    ));

    let documenti: Vec<_> = progetto.pagine.iter().filter(|p| p.documento).collect();
    if !documenti.is_empty() {
        esito.push_str(&format!("## {}\n\n", scegli("Documenti", "Documents")));
        for pagina in documenti {
            sezione(&mut esito, "###", &pagina.id, &pagina.testo);
        }
    }

    for dominio in &progetto.domini {
        let pagine: Vec<_> = progetto.pagine.iter().filter(|p| !p.documento && &p.dominio == dominio).collect();
        if pagine.is_empty() {
            continue;
        }
        esito.push_str(&format!("## {}: {dominio}\n\n", scegli("Dominio", "Domain")));
        for pagina in pagine {
            sezione(&mut esito, "###", &pagina.id, &pagina.testo);
            // I numeri che la persona ha regolato fanno parte della descrizione.
            let cursori: Vec<&Cursore> = valori.get(&pagina.id).map(|c| c.values().collect()).unwrap_or_default();
            if !cursori.is_empty() {
                esito.push_str(scegli("Valori regolati:\n", "Tuned values:\n"));
                for c in cursori {
                    esito.push_str(&format!(
                        "- {}: {} ({} {} {} {})\n",
                        c.etichetta,
                        numero(c.valore),
                        scegli("tra", "between"),
                        numero(c.min),
                        scegli("e", "and"),
                        numero(c.max)
                    ));
                }
                esito.push('\n');
            }
        }
    }

    if !progetto.relazioni.is_empty() {
        esito.push_str(&format!("## {}\n\n", scegli("Relazioni tra i domini", "Relations between domains")));
        for relazione in &progetto.relazioni {
            let titolo = if relazione.domini.len() == 2 {
                format!("{} ↔ {}", relazione.domini[0], relazione.domini[1])
            } else {
                relazione.nome().to_string()
            };
            sezione(&mut esito, "###", &titolo, &relazione.testo);
        }
    }

    Ok(format!("{}\n", esito.trim_end()))
}
