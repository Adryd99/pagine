# Pagine, app nativa

L'IDE in cui descrivi il software a parole, come app desktop nativa.

È scritta in Rust. La finestra è disegnata con egui sopra wgpu, lo stesso strato grafico di Ferro. Il motore delle pagine gira dentro l'app: non servono Node, un browser o un server.

## Avviare l'app

Dalla cartella `nativa`:

```
cargo run --release -p pagine
```

L'eseguibile è `target/release/pagine.exe`: si può copiare e avviare con un doppio clic.

Alla prima apertura compare la schermata di benvenuto, con «Nuovo progetto» e «Apri un progetto». L'app ricorda i progetti recenti e riapre l'ultimo.

## Cosa c'è nella finestra

| Zona | Cosa fa |
| --- | --- |
| Striscia a sinistra | Progetto, Mappa, Valori, Build. In fondo: esporta il progetto, impostazioni dell'agente, chiudi il progetto, lingua (italiano o inglese), tema chiaro o scuro |
| Build | La struttura del codice prodotto: i file, la pagina che ha generato ognuno, e il contenuto in sola lettura |
| Albero | Domini, pagine e relazioni, con un'icona per tipo e un puntino per lo stato |
| Barra in alto | Avvia la build. Mentre gira mostra una barra di avanzamento, la pagina e il passo in corso, e i tempi. Alla fine dice com'è andata, pagina per pagina |
| Mappa | I domini come riquadri, le relazioni come linee |
| Pagina | Il testo, il riepilogo «ho capito che» da confermare, i cursori |
| Valori | Tutti i cursori del progetto insieme |
| Chat, a destra | Parli con il responsabile della pagina aperta, oppure con il coordinatore. Parte in alto e cresce con la conversazione |

## Documenti

Non tutte le pagine sono parti da costruire. Visione, stile grafico, appunti e roadmap descrivono il progetto, ma non sono codice.

- Nell'intestazione di una pagina, «È un documento» la segna come documento.
- Un documento ha un bollino con la D, non ha stato, e la build lo salta.
- Se la pagina era già stata costruita, alla build successiva il suo codice viene tolto.
- «Torna pagina di gioco» la rimette tra le pagine da costruire.

L'elenco dei documenti sta in `progetto.json`, alla voce `documenti`.

## Costruire una pagina sola

Nell'intestazione di una pagina da costruire c'è «Costruisci questa pagina»: costruisce solo quella e lascia le altre come sono. Con un modello vero ogni pagina richiede alcuni minuti, quindi conviene quando stai lavorando su una cosa alla volta.

Durante una build di più pagine, dopo la prima pagina finita compare una stima del tempo che manca.

## Il coordinatore

Ogni pagina è costruita da un agente che vede solo la sua pagina. Il coordinatore è l'unico che vede tutto il progetto, documenti compresi. Lavora due volte.

**Prima delle pagine: la guida comune.**
- Legge tutte le pagine, i documenti e le relazioni, e scrive una guida: come gira il gioco, le scelte comuni, cosa espone e cosa usa ogni pagina.
- Ogni agente che scrive il codice riceve la guida insieme alla sua pagina.
- La guida si rifà solo se il progetto è cambiato. Si legge nel pannello della build, alla voce «Guida del coordinatore».

**Dopo le pagine: il gioco intero.**
- Quando tutte le pagine sono costruite, il coordinatore mette insieme il gioco: la scena con cui parte e la colla tra i domini.
- Non può modificare il codice delle pagine. Ha i suoi controlli, come ogni pagina.
- Si rifà quando cambia qualcosa nel progetto. Se resta solo questo da fare, il pulsante diventa «Metti insieme il gioco».
- Non parte se una pagina è ferma (domande, conferma, controlli falliti), né quando costruisci una pagina sola.

Nelle impostazioni dell'agente il coordinatore ha il suo modello e il suo impegno. Con il motore `prova` il gioco intero è spento; si accende con `"insieme": true` in `progetto.json` (e si spegne con `false` negli altri motori).

## Rispondere mentre la build lavora

Se una pagina si ferma per una domanda, o aspetta la conferma del riepilogo, non serve attendere la fine della build.

- Nel pannello della build, sotto la pagina ferma, compaiono le domande con una casella ciascuna, oppure il riepilogo con «Conferma».
- Si può fare lo stesso dalla pagina aperta, tranne che sulla pagina in lavorazione in quel momento.
- La build riprende quella pagina da sola, dopo le altre, nella stessa build.
- Le pagine a cui non rispondi restano ferme: la build non le riprova.

## Interrompere la build

Mentre la build gira, accanto al pulsante compare «Interrompi».

- Le pagine già finite restano costruite.
- La pagina in corso viene tolta dalla cartella del codice: non resta nulla a metà.
- Alla build successiva si riparte da ciò che mancava.

## La chat

Nella chat parli con chi conosce le cose. Chi risponde può leggere il codice, ma non modificarlo.

- **Chat di una pagina.** Con una pagina aperta parli con il responsabile di quella pagina. Puoi chiedergli del testo, della build (a che punto è, perché non riesce) e del codice, oppure ragionare con lui. Se decidi qualcosa, lo scrive nella pagina.
- **Chat del coordinatore.** Senza pagine aperte parli con il coordinatore, che vede tutto il progetto. Risponde alle domande sull'insieme e gira quelle sui dettagli alla pagina responsabile, fino a tre pagine per messaggio. Le risposte delle pagine compaiono sotto la sua, con il nome della pagina.
- **Scrivere.** Una domanda non cambia nulla. Solo ciò che dichiari o decidi finisce nelle pagine.
- **Togliere.** Se dici al coordinatore di togliere qualcosa da tutto, lui cerca in ogni pagina, documento e relazione: riscrive le pagine che ne parlano ed elimina quelle che parlano solo di quello. Sotto la risposta vedi, pagina per pagina, le righe sparite (−) e quelle nuove (+).
- **Memoria.** L'agente vede gli ultimi otto scambi della conversazione in cui stai scrivendo.
- **Domande.** Se l'agente chiede un chiarimento, sotto la domanda c'è una casella per rispondere.
- **Allegati.** Il pulsante «Allega» sceglie uno o più file; si possono anche trascinare sulla finestra. Vengono copiati nella cartella `allegati` del progetto, e l'agente li apre prima di rispondere.
- **Annulla.** Ogni risposta ha un pulsante per annullare ciò che ha scritto.

## Togliere qualcosa da tutto il progetto

Togliere una meccanica dalle pagine non basta: il codice già costruito la usa ancora, anche in altri moduli.

- Quando la chat riscrive o elimina una pagina, il motore se lo segna.
- Alla build successiva, prima di ogni pagina, il coordinatore fa pulizia: toglie dal codice di tutti i moduli ciò che non c'è più. È l'unico momento in cui un agente può modificare tutti i moduli insieme.
- Poi le pagine cambiate vengono ricostruite come sempre.
- Se annulli il messaggio della chat prima della build, la pulizia non parte.

## Esportare il progetto

Il pulsante con la freccia in su, nella striscia a sinistra, salva in un solo file Markdown tutto ciò che hai scritto a parole: documenti, pagine per dominio, relazioni e valori regolati. Non contiene codice né stato della build. Si può dare a un altro modello come guida.

## Modello e impegno

L'ingranaggio nella striscia a sinistra apre le impostazioni dell'agente: quale modello di Claude Code usare e quanto deve impegnarsi.

- Si sceglie una volta in generale, e poi, se serve, per ogni tipo di lavoro: chat, riepilogo, scrittura del codice, scrittura dei controlli.
- «Predefinito» lascia decidere a Claude Code. «Come in generale» fa valere la scelta generale.
- I livelli di impegno sono cinque: basso, medio, alto, molto alto, massimo.

Le scelte finiscono in `progetto.json`:

```json
"agente": {
  "tipo": "claude",
  "modello": "sonnet",
  "impegno": "medium",
  "lavori": {
    "chat": { "modello": "haiku", "impegno": "low" },
    "codice": { "modello": "opus", "impegno": "high" }
  }
}
```

## Motori di gioco

Si sceglie quando si crea il progetto, e sta in `progetto.json` alla voce `motore`.

| Motore | A cosa serve |
| --- | --- |
| `ferro` | L'engine Ferro. Il codice finisce in `games/<gioco>` dentro Ferro |
| `node` | JavaScript, per prove veloci senza engine. Richiede Node installato |
| `prova` | Nessun linguaggio e nessun modello: per provare l'app |

## Come è fatto il codice

| Cartella | Contenuto |
| --- | --- |
| `motore/` | Il motore delle pagine: progetto, blocco, profili, agenti, build, chat |
| `motore/tests/` | Le prove del motore, fatte con un agente finto |
| `app/` | La finestra: tema, icone, albero, pagina, mappa, chat, barra della build |

Le prove si lanciano con `cargo test -p pagine_motore`.

## Verifiche con immagine

Per controllare l'aspetto senza usare l'app a mano, si può compilare con `--features istantanea`. Con la variabile `PAGINE_ISTANTANEA=<file.png>` l'app salva un'immagine della finestra e si chiude. `PAGINE_COPIONE` elenca le azioni da fare prima della foto: i dettagli sono in `app/src/istantanea.rs`.

## Cosa serve

- Rust, per compilare.
- Claude Code installato e con il login fatto, per usare un modello vero.
