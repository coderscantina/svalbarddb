# Milestone 11: integrated release gate

Status: prepared, not run. Everything that needs no money, no reference host and no production publish is done: the target checklist with how each number is measured, the Stripe acceptable use check, the release-blocker review, the run script and dry runs. On Mike's go (2026-12-07) six of the seven release blockers are fixed in code and data; the seventh, the first real release, is Mike's to run. The gate itself waits on Mike (last section). Mike decides the launch.

Prepared on 2026-12-07 on branch `m11-release-gate` from public `main` at de0f4d0, cloud repo `main` at 19be098. Machine: MacBook, Apple M-series, 32 GB unified, macOS 27.2.1, rustc and cargo 1.100.0. This Mac is not the 24 GB reference host.

## Run script

[docs/operations/release-gate.md](../docs/operations/release-gate.md): preconditions, purchase and activation, the wizard build with the expected plan per profile, the offline run per slot and profile with launch steps and pass checks, the update after a catalog change, and how each target is measured.

## Targets

| Target | How it is measured | Dry run (this Mac, not the gate) | Gate result |
| --- | --- | --- | --- |
| Platforms: macOS arm64, Windows x64, Linux x64 and arm64 | CI green on all four, release workflow builds all four | CI on `main` fails: macOS (`plan_redistributable` tests: `svalbard activate` fails in CI), Windows (clippy, unused import in `svalbard-cli`). Linux passes. | Not run |
| Planner under 200 ms, full catalog, three profiles | 30 timed runs after 3 warmups of `svalbard plan` with all 39 slot entries, `--template m-series-24 --template rtx-16-32 --profile host.json --capacity 1TB --lang en --lang de`, whole process including signature check | Median 7.6 ms, max 7.9 ms (seed catalog compiled at revision 2026.12.07.1, signed with the test key) | Not run on the reference hosts |
| Downloads resume, stream sha256, saturate 1 Gbit | Resume by cutting the network mid-file during the gate sync; sync summary vs line speed and drive write speed | 04: 124.3 MB/s of a throttled 125 MB/s local link, resume and streaming hash covered by tests. Fixture sync: 45 files, then `verify` 0 corrupt. | Not run |
| `svalbard update` on an unchanged kit under 5 s | `time svalbard update --kit <drive>`, three times | Fixture Pro kit, fixture licensing API on 127.0.0.1: 0.11, 0.12, 0.13 s | Not run |
| Release gate: 1 TB kit synced, verified with Wi-Fi off, every slot's runner launched with its model | Sections 2 to 4 of the run script | Plan only: every entry fits, 627.8 GB of 980 GB ([plan output](m11/dry-run-plan-seed-1tb.txt)) | Not run |
| `svalbard verify` within 10% of the drive's sequential read time | `dd` of the 115 GB Stack Overflow ZIM after `purge` gives the read speed; verify wall time divided by kit bytes over that speed, at most 1.10 | Not measurable without the drive | Not run |
| `svalbard` binary under 20 MB per platform | Size of each release binary | macOS arm64 release build: 6,633,968 bytes (6.6 MB). Others not built here. | Not run |

## Dry runs

All against local data, no public internet except where noted.

1. Seed catalog: `catalog-build compile --catalog catalog --revision 2026.12.07.1` in the cloud repo, `sign` with the public test key `test-1`, `verify`: `free: revision 2026.12.07.1, 11 entries`, `pro: revision 2026.12.07.1, 47 entries`.
2. `svalbard` built with `--release --features test-key` (so it trusts the test key), activated with `SVAL-VA1D-TEST-0007` against the fixture server on port 8765, then planned the signed seed for both templates and this Mac at 1 TB with every slot entry. Result in [m11/dry-run-plan-seed-1tb.txt](m11/dry-run-plan-seed-1tb.txt). The picks match the 09 fit table: the Mac gets no video and no `chroma1-hd`, the RTX profile gets q3 variants of the 27B models and whisper-cpp for `whisper-small`.
3. Fixture end to end, release build with `test-key`, `SVALBARD_SKIP_SELF_UPDATE=1`: `plan --json` of the fixture Pro catalog for both templates, `sync` (45 files, 339.7 kB), `verify` (45 ok, 0 missing, 0 corrupt), `update` unchanged three times (0.11 to 0.13 s), then a catalog change: a copy of the fixture Pro catalog at revision `2026.12.07.2` with one file of `qwen3.8-4b` changed, signed with the test key and served from a second local port. `update --dry-run` listed `To download: 1 files, 1.1 kB`, `update` downloaded only `models/chat/qwen3.8-4b/q8-0/qwen3.8-4b-q8_0.gguf`, `verify` stayed clean.
4. Not dry-run: the wizard against the seed catalog (it runs the same planner as step 2), and `verify` timing on a large kit.

## Stripe acceptable use

Checked against Stripe's [prohibited and restricted businesses list](https://stripe.com/legal/restricted-businesses) (last updated 2026-09-22) and the [services agreement](https://stripe.com/legal/ssa) (last modified 2026-09-28), read on 2026-12-07 by an agent, not a lawyer.

Answer: selling the Pro license with the uncensored opt-ins is allowed under the written policy, with conditions. The only AI rule sits under prohibited "Adult content and services": "Any artificial-intelligence generated content that meets the above criteria", where the criteria are "Pornography and other mature audience content (including literature, imagery and other media) designed for the purpose of sexual gratification". That rule is about selling content. Nothing in the list or the agreement prohibits or restricts a general-purpose software license that can download open-weight models. We sell no content, host none of the files ([0004](../docs/decisions/0004-no-mirror.md)), and the opt-ins are off by default and never on prebuilt drives ([0011](../docs/decisions/0011-uncensored-slot.md)).

The risk left is discretionary: the agreement lets Stripe suspend a business that "enables or facilitates (or may enable or facilitate) illegal or prohibited transactions" or "presents an unacceptable risk". To stay clear of it:

- Describe the opt-ins neutrally on the website, in the catalog summaries and in the wizard. No "NSFW", "no limits" or "bypass safety" wording, no sample outputs. `chroma1-hd`'s summary ("Uncensored image model without content filtering") is fine; the uncensored chat summary should read the same way.
- Keep the uncensored entries out of marketing and out of the prebuilt drive listing.
- Prebuilt drives: the drive runbook relied on `--redistributable-only` to keep the opt-ins off, but `chroma1-hd` is `redistributable = true`, so it would have passed. The [drive runbook](../docs/operations/drive-fulfillment.md) now names the opt-in entries to leave out. A planner flag that refuses opt-in entries would make this a check instead of a rule (follow-up).

Not consulted: Stripe's FAQ on prohibited businesses and Stripe support. If Mike wants certainty before launch, ask Stripe support with the product description above.

## Release-blocker review of the known gaps

Every entry in the [known gaps](../docs/milestones/README.md#known-gaps) of the milestone index, judged against v1 as the briefing defines it: a Pro kit built with `svalbard` works offline, and prebuilt drives are sold. A blocker must be fixed or explicitly waived by Mike before launch.

### Blockers

| Gap | Why it blocks | Smallest fix | Owner |
| --- | --- | --- | --- |
| CI fails on macOS (`plan_redistributable`: `svalbard activate` fails in CI) and Windows (clippy, unused import) | The release workflow builds from the same code, and two of four platforms are red. Linux runs nowhere else. | Fix the test setup and the import, get CI green on all four | Client engineer |
| No command writes `START.html` or `start/` | The kit layout contract promises them for Pro kits, and the gate's offline runs need manual launch steps for every runner. A prebuilt drive buyer cannot start anything. | Generate them from the lock on sync and update, with the launch rules in the 09 evidence | Client engineer, contract owner for the launch fields |
| Runner archives are placed as downloaded, not extracted; the catalog has no field for it | Same: runners do not start from the kit without manual unpacking. | Additive catalog field naming the archives to extract, and extraction in sync | Contract owner, then client engineer |
| `Lock` and the catalog types use `deny_unknown_fields` | Every v1 build on a drive lives forever. Once one ships, any additive catalog or lock field breaks it, against the compatibility promise. Must change before the first release, not after. | Drop `deny_unknown_fields` on the v1 types, keep a test that an extra field parses | Contract owner |
| The licensing webhook ignores `checkout.session.async_payment_succeeded` | A buyer paying by a delayed method is charged and gets no key. | Either payment links that offer card and wallets only (Stripe setup, no code), or handle the event | Mike (setup) or cloud engineer |
| `LICENSES/<entry>.txt` holds the license id and link, not the text | Blocks prebuilt drives only: we redistribute those files, and Apache-2.0, GPL and CC-BY-SA ask for the license text or notice to go with them. LTX-2.3 also needs a Gemma notice. Kits users download themselves are not affected. | Carry license texts in the catalog or ship them per runner and model on the drive | Contract owner, curator |
| The release workflow and its Windows and Linux builds have never run | No release, no self-update, no `bin/` for other platforms on the kit | The test release in [release.md](../docs/operations/release.md) | Mike |

The four license calls and the MiniMax Music 3 decision from 09 also block prebuilt drive sales until Mike makes them (milestone index, open decisions).

### Not blockers

- Kokoro's license is an SPDX expression, the contract says id: a contract wording fix.
- The fit rule cannot express VRAM plus RAM: worked around with q3 variants.
- The planner defaults `wikipedia-en` to maxi on a 256 GB drive: matters for small free kits, not for the 1 TB gate or prebuilt drives. Worth fixing soon.
- The fixture `tool/ghidra` names Temurin 21: fixture only.
- Contract request for the entitlement error codes: documentation.
- `revision` is an unchecked string; `minimum_client` is compared as calver since 05.
- M02 verified on one Mac only: the gate covers the Windows host, CI covers Linux.
- `svalbard deactivate` frees only the current device: support can free a lost device from the cloud side.
- No license status command.
- `svalbard sync` takes a catalog URL and does not ask for the Pro one; `svalbard update` does.
- `svalbard sync` puts only the running binary in `bin/`: `svalbard update` fills the rest once a release exists (run script step 2.5).
- A lock `selection` cannot pin a variant.
- `svalbard plan` plans against capacity, not free space, and estimates build sizes from the running binary.
- Self-update on Windows is untested: the gate's update step on the PC tests it.
- The wizard's review commands cannot reproduce a Pro plan.
- A vanished entry lists its runner files as kept: noise only.
- The wizard was checked in a macOS terminal only: the gate runs it on the Mac; the PC run uses the CLI.
- Windows builds are not Authenticode-signed: a decision with a recommendation, SmartScreen warns but works.
- `test-key` builds trust the fixture key: refused on tags by `release-build.sh`.
- `stripe-products.sh` and `release-publish.sh` need bash 4.4.

### Resolved since they were recorded

- The catalog and release URLs are deployed (2026-12-07).
- The cloud workspace pins `svalbard-schema` by GitHub commit since the repos were pushed.

### New gap found here

- The planner counts a file once per platform even when it is the same file: the Ubuntu and SystemRescue ISOs are listed per platform and count 13.0 GB and 2.9 GB for two platforms, and the 8 GB Qwen 3 text encoder counts for both Flux and Z-Image. The kit stores them twice too, since paths differ. Not a blocker at 1 TB (628 of 980 GB); it wastes about 17 GB. Fix: place a file once per sha256 and reference it, or let tool files that are the same on every platform live under one path (contract owner).

## Blocker fixes

Done on 2026-12-07 on `m11-release-gate` (public) and cloud `main`, by the integration owner and three subagents.

| Blocker | Fix | Where | Verified |
| --- | --- | --- | --- |
| CI red on macOS and Windows | The macOS failure was a real bug: without `--label`, `activate` sent the hostname, and GitHub's macOS runner hostnames are longer than the API's 64 characters. The default label is now the hostname cut to 64 characters, in the CLI and the wizard. The wizard test helpers used only by the unix test are gated, which fixes Windows clippy. | public 71c1c53 | Tests and clippy on macOS. The Windows clippy run needs CI: cross-checking fails locally because `aws-lc-sys` needs the MSVC headers. |
| No start page or `start/` scripts | `svalbard launch [--kit DIR] <entry> [--runner ID] [--dry-run] [-- ARGS]`. Sync and update write `START.html` and `start/<platform>/<slot>-<entry>.(sh\|cmd)` on Pro kits, launch lines in `README.txt` on free kits. [0014](../docs/decisions/0014-launch-on-the-host.md) | public 28f2bd1, 4c55fd9 | Unit tests per archive format, path escapes, placeholder expansion and variant choice; a CLI test that syncs a fixture Pro kit, checks the page and scripts, and launches an entry offline through its script. `START.html` checked in a rendered preview. |
| Runner archives not extracted | `svalbard launch` unpacks a build's `extract` archives into the host cache on first start (`.zip`, `.tar.gz`, `.tar.bz2`, `.tar.xz`, `.7z`), never onto the kit, then runs `setup` once. New optional catalog fields `extract`, `setup`, `env`, `launch` on builds and per-runner `launch` arguments on variants. The seed catalog has launch data for every runner and entry, with every `{dir}` path taken from the real archive listings. | public 76909db; cloud `m11-catalog-launch` | macOS runs of llama.cpp, mlx-lm (offline wheel install), ComfyUI (`--quick-test-for-ci`), sherpa-onnx speech to text and text to speech, kiwix-serve, VersaTiles and audio.cpp `--version` from their real archives. Windows and Linux builds checked by archive listing only. |
| `deny_unknown_fields` on v1 types | Removed from every catalog, lock and entitlement type. `svalbard_schema::unknown_keys` keeps curator sources strict in the fixture builder and in `catalog-build`. | public 76909db; cloud `m11-catalog-launch` | A test that extra fields at every level parse; a test that a misspelled source key fails. |
| Delayed payments get no key | The webhook issues the key on `checkout.session.async_payment_succeeded`, logs `async_payment_failed`, and keeps one key per checkout session whatever the event order. | cloud 735e13f | Five webhook tests against DynamoDB Local. |
| License texts on prebuilt drives | 63 pinned license files added: 33 for models and libraries (with Gemma's notice for LTX-2.3), 30 for runner and tool builds whose archives carry none. `catalog-build check` fails a redistributable slot entry whose variant has no license file. | cloud `m11-catalog-launch` | `catalog-build check`: `ok: 48 entries, 1020 files`; compile, sign with the test key and verify: free 12 entries, pro 48, revision 2026.12.07.2. |
| The release workflow has never run | Not code. Mike pushes, adds the secrets and runs the test release. | | |

End to end on this Mac (not the reference host, Wi-Fi on): the seed catalog at cloud `main` 6316a7d compiled as revision 2026.12.07.3 and signed with the test key, a free kit planned for this Mac with `qwen3.5-4b`, `kokoro-82m` and `whisper-small`, synced from upstream (388 files, 4.3 GB in 47 s, 90 MB/s), verified clean. `svalbard launch kokoro-82m -- "Water must boil for one minute."` unpacked sherpa-onnx and spoke the sentence in 9.8 s. `svalbard launch qwen3.5-4b` unpacked llama.cpp b12977 and served `qwen3.5-4b` on port 8080 after 17 s; a chat request answered "Boiling, Filtration, Chlorination" at 31 tokens/s.

That sync also found a bug: `sherpa-onnx` and the new `sherpa-onnx-tts` runner list the same archive, and their downloads shared one partial file named by sha256, so one path failed until a second sync. Paths that share a file now download it once and copy it (public f684312, with a test). The ISOs and the Ghidra zip, listed per platform, hit the same bug on the gate kit.

Left manual by design, for the gate to record: Handy (installer or app, the Parakeet GGUF copied into its models folder by hand), the Node, Python, Rust and Git installers on macOS and Windows, and opening the browser for the web UIs. A follow-up could let a build name a URL that `svalbard launch` opens once the server answers.

New for Mike: prebuilt drives would ship copyleft binaries (Git for Windows, Ventoy, the Ubuntu and SystemRescue ISOs, Kiwix, ComfyUI, the espeak-ng data in Kokoro, Temurin, Ghidra's GPL parts). GPL asks for the source or a written offer with commercial copies. The NVIDIA CUDA runtime DLLs ship under NVIDIA's EULA. Recommendation: put a written source offer (pointing at the pinned upstream source releases) in `LICENSES/` on prebuilt drives, and drop the unused espeak-ng data from Kokoro.

## Acceptance criteria

| Criterion | Result |
| --- | --- |
| Every agreed target passes, with numbers in the report | Not verified. Measurement method for each target is in the run script; dry-run numbers above pass for planner time, unchanged update and binary size on macOS. |
| Every slot on the kit launched offline on each reference host it fits, or the report says why not | Not verified. Run script lists every slot and profile; the "does not fit" cells come from the planner. |
| No open known gaps marked as release blockers | Six of seven fixed (see blocker fixes). Open: the first real release, which needs Mike's push and secrets, and the GPL source question for prebuilt drives. |
| Stripe acceptable use checked against the uncensored opt-ins | Pass, with conditions (section above). |

## Checks

- Preparation: no crate changed. The dry runs used release builds of `svalbard-cli` (with and without `test-key`), `svalbard-fixtures` and the cloud repo's `catalog-build`, all with `cargo +1.100.0`.
- Blocker fixes, public `m11-release-gate`: `cargo +1.100.0 fmt --all --check`, `clippy --workspace --all-targets -- -D warnings` and `test --workspace` pass on macOS arm64 (120 tests, 1 ignored throughput test), then `test -p svalbard-core -p svalbard-cli` again after the argument passthrough. Release binary with `svalbard launch`: 7,344,768 bytes on macOS arm64.
- Cloud: `catalog-build` fmt, clippy and 8 tests; `lambda-licensing` fmt, clippy and 20 tests against DynamoDB Local; `catalog-build check`, compile, sign and verify as in the table above.
- Not run: anything on Windows or Linux.

## Waiting on Mike

- Push both repos' `main` so CI runs on all four platforms and the cloud workspace can fetch the new schema pin.
- Decide on the GPL source offer for prebuilt drives (blocker fixes section).
- Add `checkout.session.async_payment_succeeded` and `checkout.session.async_payment_failed` to the live Stripe webhook endpoint, and deploy the licensing stack.
- Publish the seed: push the cloud repo, dispatch `catalog publish` with `stage=production`.
- Run the test release (release runbook) so `release.json` lists all four platforms.
- Stripe live setup: products, payment links, webhook secret. Then buy one Pro key with a real card.
- A 1 TB drive and both reference hosts (24 GB M-series Mac, RTX 16 GB / 32 GB RAM PC), then sections 1 to 5 of the run script with Wi-Fi off.
- Optionally ask Stripe support about the uncensored opt-ins.
- The four open decisions from 09.
