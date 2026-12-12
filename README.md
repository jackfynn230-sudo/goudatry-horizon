# GoudaTry for Horizon

GoudaTry features rewritten natively in Rust for [Horizon](https://playhorizon.dev) (Minecraft 26.3).
One mod, id `goudatry`, one folder per feature under `src/<feature>/`; `src/lib.rs` wires them in.

| Feature | Folder | Status |
| --- | --- | --- |
| Injuries, Phase 1 (body core) | `src/injury/` | play-tested by Jack (body HUD works): [docs/PHASE1.md](docs/PHASE1.md) |
| Injuries, Phase 2 (amputation) | `src/injury/` | built into GTmod (`native-11cd443-bf01e76e179a`), awaiting play-test: [docs/PHASE2.md](docs/PHASE2.md) |
| Terrain: Wild Overworld, first slice | `src/terrain/` | built into GTmod with injury Phase 1, awaiting play-test: [docs/TERRAIN.md](docs/TERRAIN.md) |

Pinned to the Dec 6 Nightly SDK (`11cd443`, Rust 1.99.1). The SDK lives in `.horizon/sdk` (not in git).

- Check: `cargo +1.99.1-x86_64-pc-windows-gnu check`, with `CARGO_TARGET_DIR` outside the project.
- Build into the GTmod instance:
  `horizon-launcher native-build "<this folder>" --instance gtmod --version nightly-2026-12-06-11cd443`,
  then confirm with `horizon-launcher --json instance list` that GTmod plays the new `native-11cd443-*` version.

Lesson from the scout: always write full ids (`goudatry:bandage`); a bare name resolves to `minecraft:`.
