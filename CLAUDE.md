# Riri / Hey Computer — permanent development instructions

> Full project context, architecture and the macOS porting plan are in **HANDOFF.md** — read it first.
> The "Environment rules" section at the bottom is for the owner's Windows PC only (drive D:/C:); ignore it on the Mac.
> Note: the owner has now explicitly authorized publishing this repo publicly on GitHub (still no open-source license; all rights reserved).

Copyright © 2026 Mayank Singh. All rights reserved.

## Non-negotiable: Riri is an original, proprietary product

- Riri is an **independently developed, proprietary commercial product owned by Mayank Singh**. It is NOT a fork, derivative, rebrand or clone of Handy, HeyClicky or any other application.
- Never clone, download, fork, copy, port or translate the source code, structure, assets, branding or distinctive UI of Handy (cjpais/Handy), HeyClicky (farzaa/clicky) or similar apps into this project. They may be studied remotely (docs / reading source in the browser) for technical concepts only; implement everything independently from official docs and standard libraries.
- All branding is original: name, logo, icons, tray icon, cursor companion, tooltip, animations, palette, typography, sounds, installer, app/package identifiers, executable names.
- Do not publish the repo, push to any remote, or upload source anywhere without Mayank's explicit authorization. Do not apply an open-source license to Riri's code.
- Original source files carry: `Copyright © 2026 Mayank Singh. All rights reserved.`

## Dependencies
- Prefer permissive licenses (MIT, Apache-2.0, BSD). No GPL / AGPL / SSPL / source-available dependencies without Mayank's explicit approval.
- Before adding any dependency (including transitive deps, inference runtimes and model weights): verify license, commercial use, proprietary distribution, attribution/redistribution requirements. Record it in `DEPENDENCIES.md` and `THIRD_PARTY_NOTICES.md`.
- Keep the AI integration modular so an officially supported commercial Claude integration can replace the Claude Code CLI bridge. Document whether distributing a Claude Code–driven app commercially is permitted; do not assume a personal subscription allows it.

## Required docs
LICENSE (proprietary), THIRD_PARTY_NOTICES.md, DEPENDENCIES.md, IP_OWNERSHIP.md, ARCHITECTURE.md, CLAUDE.md.

## Environment rules (user's machine)
- Everything (files, packages, caches, tools, models, runtime data) lives on D:. C: has ~0.2 GB free. Do not grow C: by more than 1 MB without asking first.
- Riri runtime data dir: `D:\Claude Code\RIri Data`.
- Do not make assumptions; ask Mayank clarifying questions.
- Obtain confirmation before destructive cleanup. Preserve unrelated user files.
