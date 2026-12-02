<h1 align="center">Pagine</h1>

<p align="center">
  <strong>Describe your software in plain words. A team of AI agents turns it into code.</strong>
</p>

<p align="center">
  <a href="#license"><img alt="License: MIT OR Apache-2.0" src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg"></a>
  <img alt="Built with Rust" src="https://img.shields.io/badge/built%20with-Rust-orange.svg">
  <img alt="Status: prototype" src="https://img.shields.io/badge/status-prototype-yellow.svg">
</p>

<p align="center">
  <img src="docs/img/overview.png" alt="Pagine: the project map on the left, the coordinator chat on the right" width="900">
</p>

Pagine is a native desktop IDE where the source of truth is not code but **pages**: short texts in everyday language, one per topic. A character, a weapon, a game mechanic. You write what you want; agents write the code into a separate build folder, and only what changed is rebuilt.

*Pagine* is Italian for *pages*.

> **Status.** Working prototype. The interface is available in English and Italian, and the agents run on [Claude Code](https://claude.com/claude-code).

## Why

Chatting with a coding agent works well until the project grows. Then the conversation becomes the only place where decisions live, and you lose sight of what was asked, where, and why.

Pagine keeps the convenience of talking to an agent and adds structure around it:

- every decision lives in a page you can read and edit, not in a chat log;
- every page is built, checked and tracked on its own;
- one coordinator sees the whole project and holds the pieces together.

## How it works

```
 pages  ──►  coordinator  ──►  one agent per page  ──►  checks  ──►  coordinator  ──►  build folder
 (text)      shared guide      "I understood that…"     a second      assembles the     (code)
                               then code                agent         whole game
```

1. **Write pages.** Organised in a tree by domain: `characters/hero`, `weapons/dagger`. Type them directly or say them in chat and they are filed in the right place.
2. **The coordinator reads everything**, design documents included, and writes a shared guide: how the software runs, common conventions, what each page exposes and uses.
3. **Each page gets its own agent.** It first summarises what it understood; you confirm or answer its questions. Then it writes the code for that page only.
4. **A second agent writes the checks** from your confirmed summary, not from the code. Code enters the build only if the checks pass, with up to three attempts.
5. **The coordinator assembles the whole thing** once every page is built.

Change one page and only that page is rebuilt.

## Features

| | |
| --- | --- |
| **Pages and domains** | Plain-language pages in a tree. Moving or renaming a page rebuilds nothing. |
| **Relations** | Two domains talk to each other only through a relation page, such as `weapons-effects`. |
| **Sliders** | Numbers (damage, speed, duration) live outside the text. Tuning them never triggers a rebuild. |
| **Incremental build** | Fingerprints per page; progress bar, time estimate, interrupt at any time, build a single page. |
| **Answer while it builds** | Questions raised during a build can be answered right away; the page is picked up again in the same build. |
| **Isolation** | An agent cannot touch another page's files. Failed work is rolled back. |
| **Chat per page** | Talk to the agent responsible for a page about its text, its build and its code. |
| **Coordinator chat** | Ask about the project as a whole; detailed questions are forwarded to the responsible page. |
| **Remove everywhere** | Tell the coordinator to remove something from everything: it rewrites or deletes every page that mentions it, and the next build cleans the code of all modules first. |
| **Plain-text export** | Save everything written in words (documents, pages, relations, tuned values) as one Markdown file, ready to hand to another LLM. |
| **Documents** | Vision, art style and notes are pages that inform the agents but never become code. |
| **Model per job** | Choose model and effort separately for chat, summaries, coordinator, code and checks. |

## Screenshots

**A page**: its text, what the agent understood, its sliders, and a chat with the agent responsible for it.

<p align="center"><img src="docs/img/page.png" alt="A page with its summary, sliders and page chat" width="900"></p>

**A build in progress**: per-page status, time estimate, and a question you can answer without waiting for the build to finish.

<p align="center"><img src="docs/img/build.png" alt="A build in progress with a question to answer" width="900"></p>

Screenshots show a demo project running on the built-in mock agent, with hand-written sample conversations.

## Getting started

**Requirements**

- [Rust](https://rustup.rs) (stable)
- [Claude Code](https://claude.com/claude-code), installed and logged in, to build with a real model

**Run**

```sh
git clone https://github.com/Adryd99/pagine.git
cd pagine/nativa
cargo run --release -p pagine
```

Switch the interface to English with the `IT` / `EN` button in the left strip. Create a project from the welcome screen, or open the `esempio` folder. To try the app without any model, create a project with the `prova` target.

Developed and tested on Windows. The code is portable Rust, but other platforms are untested.

## Build targets

A target decides the language and the folder the code is written to.

| Target | Output |
| --- | --- |
| `node` | JavaScript modules, checked with the Node test runner |
| `ferro` | A game for Ferro, a Rust game engine: one module per page, checked with `cargo test` |
| `prova` | No language and no model, for trying the app and for the test suite |

Adding a target means implementing one trait in [`nativa/motore/src/profili.rs`](nativa/motore/src/profili.rs).

## Repository layout

| Path | Contents |
| --- | --- |
| [`nativa/motore`](nativa/motore) | The engine: project model, incremental build, agents, coordinator, chat |
| [`nativa/app`](nativa/app) | The desktop app (egui on wgpu) |
| [`esempio`](esempio) | A sample project for the `node` target |
| [`esempio-ferro`](esempio-ferro) | The same sample for the `ferro` target; adjust the engine path in `progetto.json` |
| [`nativa/README.md`](nativa/README.md) | The user guide, in Italian |

## Tests

```sh
cd nativa
cargo test -p pagine_motore
```

The suite runs on a deterministic mock agent, with no AI involved.

## Roadmap

- Agents that answer in the interface language (today they reply in Italian)
- More build targets
- Parallel page builds
- A shared engine guide, so agents do not re-read the engine for every page

## Contributing

Issues and pull requests are welcome. Code, comments and identifiers are in Italian; contributions in English are fine.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in the work by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
