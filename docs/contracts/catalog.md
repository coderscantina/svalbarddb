# Catalog contract

The catalog says what can go on a kit: every model, runner, library and tool, its files, its size, what hardware it fits, its license and where it comes from. Curators write TOML in the private cloud repo; CI compiles it to one JSON document and signs it. `svalbard` only ever reads the signed JSON. The `svalbard-schema` crate is the code form of this contract. The picks for v1 live in the [seed catalog](catalog-seed.md).

## Slots

A closed enum. Adding a slot is a schema change.

| Slot | Meaning |
| --- | --- |
| `chat` | General chat and coding LLMs |
| `chat-uncensored` | Abliterated or uncensored LLM variants, opt-in ([0011](../decisions/0011-uncensored-slot.md)) |
| `image` | Image generation |
| `video` | Video generation |
| `stt` | Speech-to-text |
| `tts` | Text-to-speech |
| `music` | Music generation |
| `library` | Offline knowledge: Kiwix ZIMs, DevDocs, maps |
| `tool` | Non-AI tools such as Ghidra |
| `runner` | Apps that load models or libraries. Not user-selectable; pulled in by `runner` refs |

## Source entry (TOML, cloud repo)

One file per entry at `catalog/<slot>/<id>.toml`.

```toml
id = "qwen3.8-27b"              # stable, kebab-case, unique across the catalog
slot = "chat"
name = "Qwen 3.8 27B"
summary = "Default chat and coding model."
tier = "free"                   # free | pro
license = "Apache-2.0"          # SPDX id or "LicenseRef-<name>"
license_url = "https://..."
redistributable = true          # may appear on prebuilt drives
upstream = "https://huggingface.co/<org>/<repo>"
status = "active"               # active | deprecated | vanished
languages = ["en"]              # optional; library ZIMs and TTS voices, matched against the kit languages
region = "AT"                   # optional; map country files, ISO 3166-1 alpha-2

[[variants]]
id = "q4-k-m"
label = "Q4_K_M + vision"
min_ram_gb = 24                 # system RAM when running on CPU or unified memory
min_vram_gb = 20                # dedicated VRAM, omit when CPU or unified is enough
min_unified_gb = 24             # Apple silicon unified memory, omit when not tested
runners = ["llama-cpp", "mlx-lm"]  # runner entry ids; Ollama is never a runner
tested_profiles = ["m-series-24", "rtx-16-32"]   # profile template ids with an evidence note

[variants.launch]               # optional; arguments per runner id that load this variant
llama-cpp = ["-m", "{model}/model-q4_k_m.gguf"]   # {model} is this variant's directory on the kit
mlx-lm = ["--model", "{model}"]

[[variants.files]]
path = "model-q4_k_m.gguf"      # relative path inside models/<slot>/<id>/<variant>/
url = "https://huggingface.co/<org>/<repo>/resolve/<commit>/model-q4_k_m.gguf"
size = 16500000000
sha256 = "<hex>"
```

Runner entries use `slot = "runner"` and replace `min_*`, `runners`, `tested_profiles` and `files` with per-platform builds. Tool entries (`slot = "tool"`) use the same shape, since tools install per platform. `label` is optional on these variants:

```toml
[[variants]]
id = "b5123"
[[variants.platforms]]
platform = "macos-arm64"        # macos-arm64 | windows-x64 | linux-x64 | linux-arm64
extract = ["llama-b5123-bin-macos-arm64.zip"]   # optional; archives unpacked into {dir} on the host
setup = [["{dir}/build/bin/llama-server", "--version"]]   # optional; run once in {dir} after unpacking
launch = ["{dir}/build/bin/llama-server", "{args}", "--port", "8080"]   # optional; starts the runner
open = "http://127.0.0.1:8080/"   # optional; web UI opened in the browser once it answers
[variants.platforms.env]        # optional; environment for setup and launch
LLAMA_ARG_HOST = "127.0.0.1"
[[variants.platforms.files]]
path = "llama-b5123-bin-macos-arm64.zip"
url = "https://github.com/..."
size = 52000000
sha256 = "<hex>"
```

`svalbard launch <entry>` starts an entry on the host it runs on ([0014](../decisions/0014-launch-on-the-host.md)). Runner archives stay on the kit as downloaded. On first launch, `svalbard` unpacks the build's `extract` files in order into `{dir}`, a directory in the host's cache for that runner, platform and version, runs each `setup` command there, and records that it did. Then it runs `launch` with `env` set and `{dir}` as the working directory. The host cache is the OS cache dir (`~/Library/Caches/svalbard`, `%LOCALAPPDATA%\svalbard`, `$XDG_CACHE_HOME/svalbard` or `~/.cache/svalbard`), or `SVALBARD_CACHE_DIR` when set. Placeholders, each replaced inside any argument and any `env` value:

| Placeholder | Becomes |
| --- | --- |
| `{dir}` | The build's unpacked directory on the host |
| `{files}` | The build's directory on the kit, `runners/<platform>/<id>/<variant>` or `tools/<platform>/<id>/<variant>` |
| `{model}` | In a variant's `launch` arguments: that variant's directory on the kit |
| `{args}` | Only as a whole argument of a build's `launch`: the launched variant's arguments for this runner, or nothing for a tool |

Substituted values are native absolute paths; text around a placeholder is used as written, so `{dir}/bin/x` works on Windows too. `svalbard launch <entry> -- <args>` appends `<args>` to the launch command, and the `start/` scripts forward their own arguments the same way. A build without `launch` cannot be launched; `START.html` then shows its files only.

When a build has `open`, an `http://` URL, `svalbard launch` polls it after starting the process until it answers any HTTP request, for up to two minutes, then opens it in the default browser: `$BROWSER` when set, else `open` on macOS, `cmd /c start` on Windows and `xdg-open` on Linux. The process stays attached either way. If the URL does not answer in time, `svalbard` says so and keeps running. `--no-open` skips this. Formats for `extract`: `.zip`, `.tar.gz`, `.tgz`, `.tar.bz2`, `.tar.xz`, `.7z`.

Rules:

- `url` pins an exact commit, tag or release asset, never a moving branch.
- Every file of a variant is listed, including vision projectors, configs and license files.
- A variant without `min_vram_gb` runs on CPU or unified memory only.
- `tested_profiles` is only set when an evidence note exists in the cloud repo.
- An entry with `languages` is offered only when it shares a language with the kit. An entry without it is language-neutral.
- No runner may update itself or reach a cloud model. Ollama is excluded for both reasons ([seed catalog](catalog-seed.md#rules-for-every-entry)).

## Catalog source (TOML, cloud repo)

The catalog-level fields live in `catalog/catalog.toml`, next to the entry directories. `CatalogSource` in `svalbard-schema` reads it.

```toml
minimum_client = "2026.12.0"
revoked_licenses = []           # optional; sha256 hashes revoked by hand
revision = "2026.12.06.1"       # optional; the build supplies it when absent
issued_at = "2026-12-06T12:00:00Z"  # optional; the build supplies it when absent

[[profiles]]
id = "m-series-24"
label = "M-series Mac 24GB"
platform = "macos-arm64"
ram_gb = 24
unified_gb = 24
gpu = "apple"
```

- The cloud pipeline leaves `revision` and `issued_at` out and sets them per build. Fixtures pin both so their output stays reproducible.
- The compiled `revoked_licenses` is this list plus the hashes the licensing service marked revoked, sorted and without duplicates.

## Fit rule

A variant fits a host profile when the profile's dedicated VRAM is at least `min_vram_gb`, or the profile has unified memory of at least `min_unified_gb`, or (with no `min_vram_gb` set) system RAM is at least `min_ram_gb`, and at least one of its runners has a build for the profile's platform. The planner picks, per slot and profile, the best fitting variant the user selected, then sums unique files across all profiles plus runners for every platform in the kit. "Best" is the catalog order of variants, which curators keep from strongest to smallest. When the whole selection at its best variants does not fit the drive, library entries step down first: each takes its next smaller fitting variant, one round over the library entries in selection order at a time, until the selection fits or every library entry is at its smallest. Models and tools keep their best variant, so on a small drive Wikipedia takes nopic instead of crowding out the chat model. A selection that pins a variant (see [kit layout](kit-layout.md#svalbardlockjson)) gets it on every profile it fits and never steps down there. The other profiles follow the rule above, and the planner says which profiles did not get the pin and why.

## Compiled catalog (JSON)

```json
{
  "schema": 1,
  "revision": "2026.12.06.1",
  "issued_at": "2026-12-06T12:00:00Z",
  "tier": "free",
  "entries": [ { "...": "the TOML entry as JSON" } ],
  "profiles": [ { "id": "m-series-24", "label": "M-series Mac 24GB", "platform": "macos-arm64", "ram_gb": 24, "unified_gb": 24, "gpu": "apple" } ],
  "revoked_licenses": [ "<sha256 of license key>" ],
  "minimum_client": "2026.12.0"
}
```

- The free catalog holds `tier = "free"` entries. The Pro catalog holds all entries. Both carry the same `profiles` and `revoked_licenses`.
- `revoked_licenses` lists hashes, never keys. See the [entitlement contract](entitlement.md).
- `minimum_client` makes older `svalbard` builds update themselves before applying the catalog.
- A catalog profile has the [host profile](kit-layout.md#host-profiles) fields except `template`. `vram_gb` and `unified_gb` are omitted when absent.
- Optional entry and variant fields (`languages`, `region`, `min_vram_gb`, `min_unified_gb`, `tested_profiles`, `launch`, runner `label`, and the build fields `extract`, `setup`, `env`, `launch`, `open`) are omitted when absent, never `null`.
- Readers ignore fields they do not know, so a v1 catalog may gain optional fields without breaking older `svalbard` builds. `catalog-build` still rejects unknown keys in the TOML sources, so curator typos fail the build. Timestamps are RFC 3339 in UTC.

## Signing

The compiled JSON is serialized canonically (sorted keys, no whitespace) and signed with Ed25519. It is published as `catalog-<tier>.json` with a detached `catalog-<tier>.json.sig` (base64). `svalbard` verifies against the public keys built into the binary and refuses unsigned or badly signed catalogs. The published file is exactly the signed canonical bytes: `svalbard` verifies those bytes against each built-in key before it parses them. Keys are sorted by their UTF-8 bytes, and the `.sig` file is standard padded base64 of the 64-byte signature. The same key pair signs the self-update [release manifest](release.md).

## Upstream status

- `active`: downloadable.
- `deprecated`: still downloadable, hidden from new plans, kept on existing kits.
- `vanished`: upstream is gone. Hidden from new plans. Kits that hold it keep it, and `svalbard update` reports it as "kept, no longer available upstream". There is no mirror ([0004](../decisions/0004-no-mirror.md)).
