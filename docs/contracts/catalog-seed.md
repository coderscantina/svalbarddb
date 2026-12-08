# Seed catalog

Agreed with Mike on 2026-12-06. This file owns which slots, runners and picks the first catalog contains, and which of them are free. The entry format belongs to the [catalog contract](catalog.md) and the drive tree to the [kit layout](kit-layout.md).

Picks are written as intent, not as pinned files. Several names come from the auto-generated captions of the "Emergency AI Kit" video (Dec 2026) and may be wrong. [Milestone 09](../milestones/09-seed-catalog.md) resolves each intent to an exact upstream repo, file, size, sha256 and license, tests it offline on a reference machine, and records any substitute in its evidence report. Sizes below are the video's figures and are only planning numbers. The resolved picks, substitutes and real sizes are in the cloud repo's `evidence/m09-seed-catalog.md`.

## Rules for every entry

- Store one quant per model, never the whole repo of quants. Do copy the small config, license and projector files (vision often sits in a second file).
- Every runner is pinned to an exact version per OS and arch, with its installer kept on the drive. No runner may update itself or call a cloud model. Ollama is excluded for that reason.
- Never put an entry on a prebuilt drive or in the free tier unless its license allows redistribution. An entry whose license bars commercial use is labeled personal use only.
- No mirror. When an upstream file vanishes, the catalog flags it and kits keep their local copy.
- Uncensored picks are opt-in, Pro only and downloaded from upstream only. They stay listed (settled 2026-12-07), and `svalbard plan --redistributable-only` refuses them ([0015](../decisions/0015-third-party-licenses-on-drives.md)).

## Profile tiers

The planner picks a variant per host profile. A tier is set by the memory a model can use: unified memory on Apple Silicon, or VRAM plus system RAM on a PC with a discrete GPU.

| Tier | Example host | Chat main | Images | Video |
| --- | --- | --- | --- | --- |
| t8 | 8 GB laptop | none (library and speech only, as Survival LLM recommends) | none | none |
| t16 | 16 GB Mac, or 16 GB GPU | about 12B, Q4, about 7 GB | yes, slow on Mac | 16 GB VRAM only |
| t24 | 24 to 32 GB Mac, or 16 GB GPU + 32 GB RAM | about 27B dense, Q4 + vision projector, about 17 GB | yes | 16 GB VRAM only |
| t64 | 64 GB+ Mac, or 24 GB+ GPU | same as t24, room for longer context | yes | yes |

## Slots

Slot ids are the ones in the [catalog contract](catalog.md#slots). Maps are `library` entries, one per country, with a `region`.

| Slot | Runner (pinned) | Picks (intent) | Tier | Approx size | Access |
| --- | --- | --- | --- | --- | --- |
| chat | llama.cpp `llama-server` on all OSes, mlx-lm on macOS | main: about 27B dense Q4 + vision (t24+), about 12B Q4 (t16); small: about 4B Q4 for easy work; MLX variants for Mac profiles | t16+ | 42 GB at t24 | Free (main and small) |
| chat-uncensored | same as chat | the abliterated copy of the main model, about 17.7 GB | t16+ | 18 GB | Pro, opt-in |
| image | ComfyUI portable, with one workflow JSON per model | Flux Klein class, about 18 GB; Z Image Turbo, 12 GB, Apache; an uncensored model (Chroma 1 HD, Apache, 17.8 GB, or an unfiltered alternative) | t16+ | about 60 GB | Pro, uncensored opt-in |
| video | ComfyUI portable | LTX 2.x class, plus a second open model; MiniMax is excluded for its license | profiles with 16 GB+ VRAM, or t64; none fits the `m-series-24` reference profile, since both models need 16 GB of dedicated VRAM or 64 GB of unified memory | about 50 GB (81 GB as resolved) | Pro, labeled "slow overnight batch" |
| stt | Handy (dictation), whisper.cpp (CPU fallback) | Parakeet v3, 0.7 GB, 25 European languages; small Whisper | all | about 2 GB | Free (whisper.cpp), Pro (Parakeet + Handy) |
| tts | Kokoro runtime; audio.cpp | Kokoro, 360 MB, Apache, on all tiers; Ming 3.0 voice cloning, 3 GB, MIT, at t24+; a multilingual TTS for languages Ming lacks | all | about 8 GB | Free (Kokoro), Pro (rest) |
| music | audio.cpp | ACE-Step 1.5 turbo, about 10 GB, MIT with an Apache-2.0 text encoder (replaced MiniMax Music 3 on 2026-12-07 for its license) | t24+ | 10 GB | Pro |
| library | Kiwix desktop and kiwix-serve | Wikipedia (nopic or maxi, per kit language); WikiMed, Wikivoyage, iFixit, survival and field manual ZIMs; DevDocs; Stack Overflow (optional, about 75 GB) | all | 53 GB for English nopic, about 10 GB survival set | Free (English Wikipedia), Pro (rest) |
| library (maps) | Organic Maps (phones), a PMTiles desktop viewer | country files picked per kit; the planner adds up their sizes | all | 1 to 100+ GB | Pro |
| tool | none (installers and archives) | Ghidra + bundled JDK; offline installers for Git, Python, Node, Rust (rustup offline) and VSCodium; Ventoy with an Ubuntu ISO and a rescue distro ISO | all | about 16 GB | Pro |

## Languages

A kit has a list of languages, which defaults to the host locale plus English. Wikipedia, WikiMed, Wikivoyage and the TTS voices follow that list. The catalog seeds EN and DE first, then FR, ES and IT.

## Start page

Every kit gets a generated, offline `START.html` at the drive root. It lists each installed slot, gives per-OS launch steps, and links scripts that start the right runner with the right model, along with the license notes. svalbard still runs no models itself. The start page is Pro. A free kit gets a plain `README.txt` with the same launch steps.

## Free and Pro

The free catalog is the core kit: chat main and small, Kokoro, whisper.cpp and English Wikipedia. Pro, at €19.90 once with lifetime updates, adds every other slot and entry above, the tested hardware profiles, the uncensored opt-ins and the start page. Every 199 EUR drive includes a Pro key.

## Budget check

At t24, with English only and no maps, video or Stack Overflow, chat at 42 GB, images at 60, audio at 22, library at 54, tools at 16 and runners at about 10 add up to about 204 GB. That fits a 256 GB drive with little room left. On the 1 TB drive, video, Stack Overflow, a second language and several countries of maps all fit.
