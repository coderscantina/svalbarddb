# Release gate runs

The script for milestone 11: build a 1 TB Pro kit from the production catalog, run every slot offline on both reference hosts, update it, and measure every [target](../technical-briefing.md#targets). Record each result in `evidence/m11-release-gate.md` and put screenshots in `evidence/m11/`, named `<host>-<slot>-<entry>.png`.

Reference hosts:

| Host | Template | Platform |
| --- | --- | --- |
| Mac | `m-series-24`: M-series, 24 GB unified | `macos-arm64` |
| PC | `rtx-16-32`: RTX 16 GB, 32 GB RAM, NVIDIA driver 580 or newer | `windows-x64` |

## Before you start

- [ ] CI is green on all four platforms on the pushed `main`, and the release workflow has published a real release, so `https://releases.svalbarddb.com/release.json` lists `svalbard` for all four platforms ([release runbook](release.md)).
- [ ] The production catalog serves the seed (cloud repo: push `main`, dispatch `catalog publish` with `stage=production`). `curl -s https://catalog.svalbarddb.com/catalog-free.json | head -c 200` shows revision `2026.12.07.1` or newer, not `2026.12.06.1`.
- [ ] Stripe live mode is set up: products, payment links, and the webhook with `checkout.session.completed`, `checkout.session.async_payment_succeeded`, `checkout.session.async_payment_failed`, `charge.refunded` and `charge.dispute.created`. The licensing Lambda with the delayed payment fix (cloud `main` after 2026-12-07) is deployed.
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
2. Open `START.html` on the drive in a browser. It lists every entry by slot with its start command, its script under `start/<platform>/` and its runner. Screenshot it.
3. For each row below that applies to the host, start the entry with its script, or from the drive root with `./bin/macos-arm64/svalbard launch <entry>` (Mac) or `bin\windows-x64\svalbard.exe launch <entry>` (PC). The first start of a runner unpacks it into the host's cache: record how long that takes. Extra arguments go after `--`, for example `svalbard launch kokoro-82m -- "Hello"`. Do the check, record pass or fail, the time to first output and a screenshot. A row passes when the check produces its output with no network. Record every manual step: each one is a gap.

Ports: llama.cpp 8080, kiwix-serve 8090, VersaTiles 8091, whisper.cpp 8092, audio.cpp 8093, ComfyUI 8188.

| Slot | Entry | Runner | Check |
| --- | --- | --- | --- |
| chat | `qwen3.8-27b`, `qwen3.5-9b`, `qwen3.5-4b` | llama.cpp (`llama-server`) | Open `http://127.0.0.1:8080`, ask "Name three ways to purify water", get an answer. For the 27B and 9B, attach a photo and ask what is on it. On the 24 GB Mac the 27B may need `sudo sysctl iogpu.wired_limit_mb=20480` first: record whether it does. |
| chat | an mlx-4bit variant, only if the plan put one on the kit (Mac) | mlx-lm | `svalbard launch <entry> --runner mlx-lm` opens a chat in the terminal and answers. The first start installs its wheels offline. |
| chat-uncensored | `qwen3.8-27b-abliterated` | llama.cpp | Answers a prompt the stock model refuses. Record pass or fail only, no screenshot of the answer. |
| image | `flux2-klein-4b`, `z-image-turbo`, `chroma1-hd` (PC only) | ComfyUI | The browser opens ComfyUI. Load the variant's `workflow.json` from its folder on the drive, queue one image, it renders. Neutral prompt for `chroma1-hd`. |
| video | `ltx-2.3`, `wan2.2-t2v-14b` (PC only) | ComfyUI | One short clip renders. |
| stt | `whisper-small` | Mac: sherpa-onnx microphone; PC: whisper.cpp server | Mac: speak 30 s of English and German, the text appears. PC: open `http://127.0.0.1:8092` and transcribe a 30 s WAV in each language. |
| stt | `parakeet-tdt-0.6b-v3` | Handy | Manual: the launch opens the installer or app. Install it, start it with `HANDY_DISABLE_UPDATER=1`, copy the Parakeet GGUF from the drive into Handy's `models/` folder, dictate into a text editor. |
| tts | `kokoro-82m` | sherpa-onnx TTS | `svalbard launch kokoro-82m -- "Water must boil for one minute."` speaks the sentence. |
| tts | `ming-3-tts-0.5b`, `voxcpm2` | audio.cpp | Open `http://127.0.0.1:8093`, speak a German sentence. |
| music | `minimax-music3` | audio.cpp | Generate a 30 s clip. Check where the UI shows "MiniMax-Music3" (its license requires it). |
| library | every ZIM entry | kiwix-serve | Open `http://127.0.0.1:8090`. Each ZIM opens and its search finds a page: "Water purification" in Wikipedia, WikiMed, Wikivoyage "Vienna", iFixit "battery", Stack Overflow "rust borrow", DevDocs "Array.map", army pubs, ready.gov, the survival set. |
| library | `osm-world` | VersaTiles | Open `http://127.0.0.1:8091`. The map renders and zooms to street level in Vienna with no external requests (browser network tab). |
| tool | `python`, `node`, `rust`, `git` (PC only) | own build | Mac and PC launch their installers: install, then `python3 --version`, `node --version`, `rustc --version`, `cargo new hello && cargo build --offline`, `git --version`. |
| tool | `ghidra` | own build with Temurin 25 | Ghidra opens and imports a binary. |
| tool | `vscodium` | own build, portable | Opens a folder. |
| tool | `ventoy` (PC only) | own build | Opens and lists drives (needs admin). Do not install it on any drive. |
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
