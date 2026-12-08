# 0015: Third-party licenses on prebuilt drives

Status: Adopted by Mike on 2026-12-08

## Problem
Prebuilt drives are sold copies, so every redistributable entry on them must allow commercial redistribution. Milestone 09 left four license calls open (Ubuntu ISO, LTX-2, iFixit, the zimgit survival set), and milestone 11 found two more: the NVIDIA CUDA runtime in the Windows llama.cpp build and the FFmpeg libraries in ComfyUI's PyAV wheels.

## Constraints
No mirror ([0004](0004-no-mirror.md)): download-only entries come from upstream, never from us. Agents read the licenses, not a lawyer. Uncensored entries never ship on drives ([0011](0011-uncensored-slot.md)).

## Choice
- Ubuntu Desktop ISO stays on drives, unmodified. Canonical's IP policy allows redistributing unmodified Ubuntu, and its GPL packages are covered by the written source offer in `LICENSES/SOURCE-OFFER.txt`.
- LTX-2.3 is download only. Each buyer accepts the LTX-2 community license and the Gemma terms upstream, so we never pass them on. Prebuilt drives carry Wan 2.2 as their only video model.
- iFixit (CC BY-NC-SA 3.0) and the zimgit survival set (mixed, unclear) stay Pro, download only from Kiwix, labelled personal use only. We sell the tool, not the content.
- The CUDA runtime ships on drives with NVIDIA's CUDA EULA (13.5.0) as a license file on the Windows llama.cpp build. The EULA's Attachment A lists the runtime as distributable with an application.
- The PyAV wheels bundle FFmpeg with x264 and x265, so they are GPL. They sit inside ComfyUI (GPL-3.0), which the source offer already lists.
- `svalbard plan --redistributable-only` refuses the `chat-uncensored` slot, and `chroma1-hd` is marked not redistributable, so the uncensored opt-ins cannot reach a drive.
- Mike's call is the sign-off. A lawyer reviews only if drive sales grow or a rights holder objects.

## Rejected alternatives
- LTX-2.3 on drives, relying on Coders Cantina staying under 10 million USD yearly revenue and on passing the Gemma agreement on.
- Moving iFixit and zimgit to the free tier, asking iFixit for permission, or dropping them.
- llama.cpp's Vulkan build, or a download-only CUDA build, on Windows drives.
- Keeping the uncensored opt-ins off drives by a runbook rule only.

## Consequences
Mac drive buyers get no video slot, since Wan 2.2 needs dedicated VRAM. Answering a source request for ComfyUI means collecting the FFmpeg, x264 and x265 sources of the PyAV build, not only ComfyUI's. Revisit this record when the revenue, the content licenses or the catalog's video models change.

## Affected contracts
None. The catalog flags and license files use existing fields.
