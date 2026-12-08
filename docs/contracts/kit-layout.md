# Kit layout contract

A kit is a directory, usually the root of an external drive, that holds everything needed offline: models, runners, libraries, `svalbard` itself for every platform and the lock file that describes it all. Any machine with the drive can verify and update it ([0006](../decisions/0006-self-contained-drive.md)).

## Drive tree

```
<kit root>/
  svalbard.lock.json
  README.txt                     how to start: which binary to run per OS
  START.html                     Pro: offline start page with every slot, launch steps and license notes
  start/<platform>/<slot>-<entry-id>.(sh|cmd)   Pro: scripts that start the right runner with the right model
  bin/<platform>/svalbard[.exe]  one build per platform in the kit
  runners/<platform>/<runner-id>/<variant>/...
  models/<slot>/<entry-id>/<variant>/...
  library/<entry-id>/<variant>/...
  tools/<platform>/<entry-id>/<variant>/...   per-platform tools such as Ghidra
  LICENSES/<entry-id>.txt        license text for every entry on the kit
  LICENSES/SOURCE-OFFER.txt      written source offer, when the kit holds GPL-family entries
  .svalbard/partial/             in-progress downloads, safe to delete
```

`<platform>` is one of `macos-arm64`, `windows-x64`, `linux-x64`, `linux-arm64`. A kit holds runners and binaries for every platform of its host profiles, plus any extra platforms the user adds.

## Host profiles

A profile describes one machine the kit should serve.

```json
{ "id": "home-mac", "template": "m-series-24", "label": "Home Mac", "platform": "macos-arm64",
  "ram_gb": 24, "vram_gb": null, "unified_gb": 24, "gpu": "apple" }
```

- `template` is a catalog profile id or `null` for a detected machine.
- `gpu` is `apple`, `nvidia`, `amd`, `intel` or `none`.
- A kit holds one or more profiles ([0005](../decisions/0005-multi-profile-kits.md)).

## svalbard.lock.json

```json
{
  "lock_version": 1,
  "kit_id": "<uuid>",
  "created_at": "2026-12-06T12:00:00Z",
  "updated_at": "2026-12-06T12:00:00Z",
  "catalog": { "tier": "pro", "revision": "2026.12.06.1" },
  "storage": { "capacity_bytes": 1000000000000, "reserve_bytes": 20000000000 },
  "profiles": [ { "...": "host profile" } ],
  "languages": ["de", "en"],
  "selection": [
    { "slot": "chat", "entry": "qwen3.8-27b" },
    { "slot": "library", "entry": "wikipedia-en", "variant": "nopic" }
  ],
  "files": [
    { "path": "models/chat/qwen3.8-27b/q4-k-m/model-q4_k_m.gguf",
      "entry": "qwen3.8-27b", "variant": "q4-k-m",
      "size": 16500000000, "sha256": "<hex>", "status": "present" }
  ],
  "client": { "version": "2026.12.0", "platforms": ["macos-arm64", "windows-x64"] }
}
```

- `selection` is what the user asked for. `files` is what the planner resolved. Update re-resolves `selection` against the new catalog.
- A selection's optional `variant` pins that variant. The planner uses it on every profile it fits and the best fitting variant on the others, and a pinned library entry does not step down on a small drive. Update keeps the pin. Absent means no pin.
- `status` is `present`, `kept` (vanished or deprecated upstream, retained) or `pending` (planned, not yet downloaded).
- The lock is written atomically (temp file plus rename) after each completed file, so an interrupted sync resumes from it.
- Files not in the lock are left alone. `svalbard` never deletes a `present` or `kept` file unless the user runs an explicit prune.
- `languages` defaults to the host locale plus English. Entries with `languages` are offered only when they match.
- `START.html` and `start/` are regenerated on every sync and update from the lock. They are Pro; a free kit gets the same launch steps in `README.txt`. Each script runs the kit's own `svalbard launch <entry>` for its platform ([0014](../decisions/0014-launch-on-the-host.md)); `START.html` lists every entry on the kit by slot with that command, the runner it uses per platform and the entry's license note.
- Runner and tool archives stay on the kit as downloaded. `svalbard launch` unpacks them into the host's cache, never onto the kit.
- Every v1 release reads a lock written by any v1 release: readers ignore fields they do not know. A release that rewrites a lock drops fields it does not know, so a field added later must be optional.
- `reserve_bytes` keeps free space for runner caches and user data. Default 2% of capacity.
