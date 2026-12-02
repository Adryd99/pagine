# Pagine

Un IDE in cui descrivi il software a parole, e una squadra di agenti lo trasforma in codice.

Invece di scrivere codice scrivi **pagine**: testi brevi, in linguaggio normale, una per argomento. Un personaggio, un'arma, una meccanica. La build legge le pagine e produce il codice in una cartella separata, ricostruendo solo ciò che è cambiato.

Pagine è un'app desktop nativa, scritta in Rust con egui. Gli agenti sono sessioni di [Claude Code](https://claude.com/claude-code).

> Stato: prototipo funzionante. Interfaccia e documentazione sono in italiano.

## L'idea

- **Pagine, non file di codice.** Ogni pagina descrive una cosa sola e sta in un albero per dominio: `personaggi/protagonista`, `armi/pugnale`.
- **Relazioni.** Due domini si parlano solo attraverso una pagina di relazione, per esempio `armi-effetti`.
- **Cursori.** I numeri (danno, velocità, durata) stanno fuori dal testo, come cursori. Cambiarli non ricostruisce nulla.
- **«Ho capito che».** Prima di scrivere codice l'agente riassume cosa ha capito, e tu confermi o rispondi alle sue domande.
- **Controlli.** Un secondo agente scrive i controlli di ogni pagina. Il codice entra nella build solo se li supera.
- **Coordinatore.** Un agente vede tutto il progetto: scrive la guida comune prima delle pagine e mette insieme il gioco intero alla fine.
- **Chat.** Parli con il responsabile di una pagina, oppure con il coordinatore, che gira le domande alla pagina giusta.
- **Documenti.** Visione, stile e appunti sono pagine che si leggono ma non diventano codice.

## Come si usa

Serve [Rust](https://rustup.rs) per compilare, e Claude Code installato e con il login fatto per usare un modello vero.

```
cd nativa
cargo run --release -p pagine
```

Tutti i dettagli sono in [nativa/README.md](nativa/README.md).

## Cosa c'è nel repository

| Cartella | Contenuto |
| --- | --- |
| `nativa/motore` | Il motore delle pagine: progetto, build incrementale, agenti, coordinatore, chat |
| `nativa/app` | L'app desktop |
| `esempio` | Un progetto di esempio che produce JavaScript |
| `esempio-ferro` | Lo stesso esempio per un engine di gioco in Rust. Il percorso dell'engine in `progetto.json` va adattato |

## Motori di destinazione

Il motore decide in che linguaggio e in quale cartella finisce il codice. Oggi ce ne sono tre: `node` (JavaScript), `ferro` (un engine di gioco in Rust) e `prova` (nessun linguaggio, per provare l'app senza modello). Aggiungerne uno vuol dire scrivere un profilo in `nativa/motore/src/profili.rs`.

## Prove

```
cd nativa
cargo test -p pagine_motore
```

Le prove usano un agente finto, senza AI: i risultati sono sempre uguali.

## Licenza

A tua scelta, una tra:

- Licenza Apache, versione 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- Licenza MIT ([LICENSE-MIT](LICENSE-MIT))

Salvo diversa indicazione esplicita, ogni contributo inviato per essere incluso nel progetto si intende rilasciato con la stessa doppia licenza, senza condizioni aggiuntive.
