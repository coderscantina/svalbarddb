# 0014: Runners unpack and launch on the host

Status: Adopted on 2026-12-07 by the integration owner for the milestone 11 release blockers, under Mike's go to handle every blocker

## Problem
Runner and tool archives sit on the kit as downloaded, and no command starts anything. The kit layout contract promises `START.html` and `start/` scripts for Pro kits, and the release gate needs every slot to start offline. The catalog has no field that says how.

## Constraints
Kits are usually exFAT so Macs and PCs share them. exFAT has no symlinks, and Python builds, ComfyUI and many tar archives contain them. The kit must stay verifiable against the lock, so nothing may be written next to the downloaded files. Start scripts must work offline on every platform without extra tools.

## Choice
Archives stay on the kit. `svalbard launch <entry>` unpacks a runner build into the host's cache on first use, runs its one-time setup, then starts it with the model's files read from the kit. The catalog says how through optional, additive fields: `extract`, `setup`, `env` and `launch` on runner and tool builds, and per-runner `launch` arguments on hardware variants. `start/` scripts and `START.html` only call `svalbard launch`, so all launch logic lives in one tested place.

## Rejected alternatives
- Unpack during sync onto the kit: breaks on exFAT symlinks, and the unpacked tree is not in the lock, so verify and prune cannot account for it.
- Shell scripts per runner and platform written by curators: four platforms times nine runners of untested shell, and Windows `cmd` cannot unpack `.7z` or `.tar.bz2`.

## Consequences
The first launch of a runner needs free space on the host for its unpacked build, a few GB for ComfyUI. Curators maintain launch data per runner and platform, and it is only proven by a run on a real host. The catalog types ignore unknown fields from now on, so these and later fields stay readable by older builds.

## Affected contracts
[Catalog](../contracts/catalog.md) builds and variants, [kit layout](../contracts/kit-layout.md) start page and scripts.
