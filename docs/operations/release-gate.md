# Release gate runs

The script for milestone 11: build a 1 TB Pro kit from the production catalog, run every slot offline on both reference hosts, update it, and measure every [target](../technical-briefing.md#targets). Record each result in `evidence/m11-release-gate.md` and put screenshots in `evidence/m11/`, named `<host>-<slot>-<entry>.png`.

Reference hosts:

| Host | Template | Platform |
| --- | --- | --- |
| Mac | `m-series-24`: M-series, 24 GB unified | `macos-arm64` |
| PC | `rtx-16-32`: RTX 16 GB, 32 GB RAM, NVIDIA driver 580 or newer | `windows-x64` |

## Before you start

- [ ] The release workflow has published a real release, so `https://releases.svalbarddb.com/release.json` lists `svalbard` for all four platforms ([release runbook](release.md)).
- [ ] The production catalog serves the seed (cloud repo: push `main`, dispatch `catalog publish` with `stage=production`). `curl -s https://catalog.svalbarddb.com/catalog-free.json | head -c 200` shows revision `2026.12.07.1` or newer, not `2026.12.06.1`.
- [ ] Stripe live mode is set up: products, payment links, webhook. Payment links offer card and wallets only, no delayed methods (known gap from 08).
- [ ] A 1 TB drive, formatted exFAT so both hosts can read and write it, mounted on the Mac as `/Volumes/SVALBARD`.
- [ ] `svalbard` from the release installed on both hosts (`svalbard --version` shows the release version).

## 1. Buy and activate

1. Buy Pro through the live payment link with a real card. Record the checkout time and when the key mail arrives.
2. On the Mac: `svalbard activate <key>`. Expect `Activated Pro on <device>`.
3. Only after the gate is done: refund the purchase in the Stripe dashboard. `svalbard update` on the kit should then fail with `license_revoked`, and after the next catalog publish the key's hash is in the catalog's `revoked_licenses`.

## 2. Build the kit from the wizard

On the Mac, with Wi-Fi on:

1. `svalbard` opens the wizard. Profiles: tick `m-series-24` and `rtx-16-32`, untick this machine unless it is the reference Mac. Storage: `/Volumes/SVALBARD`, languages `en` and `de`. Slots: select every entry, including the opt-in `qwen3.8-27b-abliterated` and `chroma1-hd`. Screenshot each step at 120x36.
2. Expected plan, from the dry run on the test-signed seed (catalog revision 2026.12.07.1): every entry fits, about 628 GB of 980 GB. The planner should pick:

   | Slot | Entry | `m-series-24` | `rtx-16-32` |
   | --- | --- | --- | --- |
   | chat | `qwen3.8-27b` | q4-k-m (llama-cpp) | q3-k-xl (llama-cpp) |
   | chat | `qwen3.5-9b`, `qwen3.5-4b` | q4-k-m (llama-cpp) | q4-k-m (llama-cpp) |
   | chat-uncensored | `qwen3.8-27b-abliterated` | q4-k (llama-cpp) | q3-k (llama-cpp) |
   | image | `flux2-klein-4b`, `z-image-turbo` | comfyui | comfyui |
   | image | `chroma1-hd` | does not fit (needs 32 GB unified) | fp8mixed (comfyui) |
   | video | `ltx-2.3`, `wan2.2-t2v-14b` | does not fit | comfyui |
   | stt | `whisper-small` | onnx-int8 (sherpa-onnx) | ggml-f16 (whisper-cpp) |
   | stt | `parakeet-tdt-0.6b-v3` | q8-0 (handy) | q8-0 (handy) |
   | tts | `kokoro-82m` | fp32 (sherpa-onnx) | fp32 (sherpa-onnx) |
   | tts | `ming-3-tts-0.5b`, `voxcpm2` | bf16 (audio-cpp) | bf16 (audio-cpp) |
   | music | `minimax-music3` | q4-0 (audio-cpp) | q4-0 (audio-cpp) |
   | library | 14 entries | kiwix, `osm-world` on versatiles | same |
   | tool | 9 entries | 7 (no `git`, `ventoy`) | all 9 |

   Any difference from this table goes in the report.
3. Sync from the wizard. Note the `Downloaded <n> files, <size> in <time>` line for the throughput target.
4. Resume check: during the sync, pull the network cable or turn off Wi-Fi for 30 s in the middle of a large file (a ZIM or a ComfyUI model), then turn it back on. If the wizard reports failures, quit and run `svalbard sync --kit /Volumes/SVALBARD`. Expect it to continue the file, not restart it, and to finish with every file verified.
5. Run `svalbard update --kit /Volumes/SVALBARD` once with Wi-Fi on. It fills `bin/` with the `svalbard` builds of the other kit platforms from the release manifest. `ls /Volumes/SVALBARD/bin` shows `macos-arm64` and `windows-x64`.

## 3. Offline runs

Do this on each host. Turn off Wi-Fi and unplug Ethernet. Check with `curl -sS -m 5 https://example.com` that there is no network.

1. `svalbard verify --kit <drive>`. Expect `0 missing, 0 corrupt`. Record the wall time (see targets) and screenshot it.
2. Runner archives are on the kit as downloaded, not extracted, and there is no start page yet (known gaps). Extract each runner you need into a scratch folder on the host, for example `~/svalbard-gate/<runner>` or `C:\svalbard-gate\<runner>`, and run it from there with the model paths on the drive. Record every manual step: they are the content the start page and `start/` scripts must automate.
3. For each row below that applies to the host: start the runner with the model, do the check, record pass or fail, the time to first output, and a screenshot. A row passes when the check produces its output with no network.

Paths are relative to the drive. `<p>` is the host's platform.

| Slot | Entry | Runner and launch | Check |
| --- | --- | --- | --- |
| chat | `qwen3.8-27b`, `qwen3.5-9b`, `qwen3.5-4b` | `llama-server -m models/chat/<entry>/<variant>/<model>.gguf --mmproj <mmproj file in the same folder> --port 8080`, from `runners/<p>/llama-cpp/b12977/`. On the 24 GB Mac the 27B models may need `sudo sysctl iogpu.wired_limit_mb=20480` first: record whether they do. | Open `http://127.0.0.1:8080`, ask "Name three ways to purify water", get an answer. For the 27B and 9B, attach a photo and ask what is on it. |
| chat | `qwen3.8-27b` mlx-4bit (Mac only, if the wizard picked it) | Unpack the python-build-standalone archive from `runners/macos-arm64/mlx-lm/`, then `python3 -m pip install --no-index --find-links wheels mlx-lm==0.32.2` and `HF_HUB_OFFLINE=1 python3 -m mlx_lm.generate --model <model folder> --prompt "..."` | Generates text. |
| chat-uncensored | `qwen3.8-27b-abliterated` | llama-server as above | Answers a prompt the stock model refuses. Do not screenshot the answer, record pass or fail only. |
| image | `flux2-klein-4b`, `z-image-turbo`, `chroma1-hd` (PC only) | ComfyUI. Mac: unpack Python, `pip install --no-index --find-links wheels`, unpack `ComfyUI-0.47.0.tar.gz`, link the variant's `models/` folders into ComfyUI's, `HF_HUB_OFFLINE=1 python main.py --offline`. PC: extract `ComfyUI_windows_portable_nvidia.7z` (Windows 11 File Explorer opens `.7z`), link the models, run `run_nvidia_gpu.bat`. Never start with `--enable-manager`. | Load the variant's pinned workflow template, queue one image, it renders. Use a neutral prompt for `chroma1-hd`. |
| video | `ltx-2.3`, `wan2.2-t2v-14b` (PC only) | ComfyUI as above | One short clip renders. |
| stt | `whisper-small` | Mac: sherpa-onnx (`sherpa-onnx-offline` with the onnx-int8 encoder, decoder and tokens). PC: `whisper-cli -m <ggml file> -f <wav>` from whisper-cpp. | Transcribes a 30 s English and a 30 s German recording. |
| stt | `parakeet-tdt-0.6b-v3` | Handy: install from `runners/<p>/handy/0.10.2/`, set `HANDY_DISABLE_UPDATER=1`, copy the GGUF into Handy's `models/` folder (portable mode on Windows: `Data/models`). | Dictation into a text editor works. |
| tts | `kokoro-82m` | `sherpa-onnx-offline-tts` with the Kokoro model, voices, tokens and data dir from `models/tts/kokoro-82m/fp32/` | Writes a WAV that plays an English sentence. |
| tts | `ming-3-tts-0.5b`, `voxcpm2` | audio.cpp from `runners/<p>/audio-cpp/0.9.7/`, started without `--ui-management` | Speaks a German sentence. |
| music | `minimax-music3` | audio.cpp as above | Generates a 30 s clip. Check where the UI shows "MiniMax-Music3" (its license requires it). |
| library | every ZIM entry | Mac: Kiwix app from the dmg, or `kiwix-serve --port 8081 <zim files>`. PC: Kiwix desktop or `kiwix-serve`. | Each ZIM opens and its search finds a page: "Water purification" in Wikipedia, WikiMed, Wikivoyage "Vienna", iFixit "battery", Stack Overflow "rust borrow", DevDocs "Array.map", army pubs, ready.gov, the survival set. |
| library | `osm-world` | `versatiles serve` with the planet file and `frontend.br.tar.gz` (see `versatiles serve --help` for the static frontend flag) | The map renders and zooms to street level in Vienna with no external requests (check the browser's network tab). |
| tool | `python`, `node`, `rust` | Unpack, run `python3 --version`, `node --version`, `rustc --version` and `cargo new hello && cargo build --offline` | Prints versions, the hello project builds. |
| tool | `ghidra` | Unpack Ghidra and the bundled Temurin 25, set `JAVA_HOME`, run `ghidraRun` | Ghidra opens and imports a binary. |
| tool | `vscodium` | Portable mode (`data` folder), `"update.mode": "none"` | Opens a folder. |
| tool | `git` (PC only) | Portable Git | `git --version`, `git init` in a scratch folder. |
| tool | `ventoy` (PC only) | Open the GUI | Lists drives. Do not install it on any drive. |
| tool | `ubuntu-desktop-iso`, `systemrescue-iso` | none | Covered by `verify`. Optional: boot in a VM. |

Rows that do not apply to a host (the "does not fit" cells in the plan table) get "not on this profile" in the report, with the planner's reason.

## 4. Update after a catalog change

1. Turn Wi-Fi back on.
2. In the cloud repo, make one small real change, for example a new revision of `devdocs-en` or a bumped `sherpa-onnx` file, and publish it with `catalog publish` to production. Record the files the change touches and their size.
3. On the PC: `svalbard update --kit <drive> --dry-run`. Expect the diff to list only the changed files. Screenshot it.
4. `svalbard update --kit <drive>`. Expect `To download:` to match the change and nothing else to download. Then run it once more and time it (target below).
5. If a newer `svalbard` release exists, this run also self-updates on Windows, which has never been tested (known gap from 05). Record what happens.

## 5. Targets

Measure on both hosts where the column says so. Record the numbers in the report's target table.

| Target | How to measure | Where |
| --- | --- | --- |
| Planner under 200 ms, full catalog, three profiles | `svalbard host --json > host.json`, then time `svalbard plan --catalog <drive>/.svalbard/catalog-pro.json --template m-series-24 --template rtx-16-32 --profile host.json --capacity 1TB <every entry id>` 30 times after 3 warmup runs, report the median and the maximum. Mac: `hyperfine -N --warmup 3 --runs 30 '<command>'`. PC: `Measure-Command { <command> }` in a loop. | Both |
| Downloads resume, verify sha256 while streaming, saturate a 1 Gbit line | Resume: step 2.4. Streaming sha256: `verify` after the sync finds 0 corrupt, and the sync never makes a second read pass. Throughput: the sync summary line, compared with the slower of the line speed (a speed test right before) and the drive's sequential write speed (`dd if=/dev/zero of=<drive>/ddtest bs=8m count=1000`, then delete `ddtest`). Upstream CDNs can be the limit: name the slowest host. | Mac |
| `svalbard update` on an unchanged kit under 5 s | `time svalbard update --kit <drive>` right after a finished update, three times, Wi-Fi on. | Both |
| Release gate run | Sections 2 to 4. | Both |
| `svalbard verify` on the full kit within 10% of the drive's sequential read time | Sequential read time = kit bytes / sequential read speed. Speed: `sudo purge`, then `dd if=<drive>/library/stackoverflow-en/<file>.zim of=/dev/null bs=8m` (115 GB, read once). Kit bytes: the total `svalbard verify` prints. Then `sudo purge` and `time svalbard verify --kit <drive>`. Pass when verify time / sequential read time is at most 1.10. | Mac |
| `svalbard` binary under 20 MB per platform | The sizes of the four release archives' `svalbard` binaries: `ls -l` after unpacking each, or the `size` fields of `release.json`. | Release |
