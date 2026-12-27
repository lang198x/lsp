# Lang198x LSP

A standalone Rust language server for vintage programming languages, with reusable analysis for [Studio198x](https://github.com/studio198x/studio198x) and other hosts. **Planning stage.** No server is available yet.

## [M1 — Standalone AMOS and Z80 editor support](https://github.com/lang198x/lsp/milestone/1)

Open a text listing, choose a profile, navigate its outline and fix errors before saving. Test both languages in VS Code, through an independent stdio client and with a direct Rust caller. Compare results with the command line on identical inputs. Track wider assembly work in [Lang198x #9](https://github.com/lang198x/lang198x/issues/9).

## Architecture decisions

Accepted 27 December 2026 for the first milestone. These decisions describe the intended implementation.

### 001 • One server, two entry points

Ship one Rust executable speaking LSP over stdio. Keep JSON-RPC, capability negotiation and editor position conversion in the executable. A separate Rust library accepts source snapshots and profiles and returns diagnostics and symbols with source identities and byte spans. This lets Studio198x embed the library or launch the same server. Studio owns the edit, build, run and debug loop. No Studio installation, database, network service or editor extension is required for analysis.

A shared process reduces packaging and protocol duplication. Isolate state per workspace and document so changing one profile cannot change another listing. Keep the library interface small until both languages exercise it.

### 002 • One source of language behaviour

Use the [AMOS](https://github.com/lang198x/amos) checker and [Z80](https://github.com/lang198x/z80-asm) front end directly. Derive outlines from their typed views or definitions. Add missing language facts upstream. Never reparse text with editor-specific rules or force a common AST. Reuse analysis within a revision.

Asm198x owns post-lowering checks such as range errors. Consume those through a shared backend interface when available. Until then, report the front-end boundary explicitly. Compare equivalent stages only and record missing backend coverage.

### 003 • Explicit profiles and evidence

Resolve explicit document choices before workspace associations, then unambiguous language defaults. Ask for configuration on ambiguous assembly files or unknown profiles. Reanalyse after configuration changes. Preserve distinctions between invalid source, unsupported syntax, missing extensions and unverified runtime behaviour where evidence permits. Acceptance by a parser proves no runtime compatibility. M1 handles text listings only. Keep tokenised AMOS files out of editable text workflows.

### 004 • Correct edits before incremental analysis

Start with full document synchronisation and UTF-16 client positions. Index lines per snapshot. Publish only current results, clear obsolete diagnostics and retain the originating file for every span. Full reanalysis costs time but simplifies parity tests. Measure before adding incremental parsing. Future include support must resolve unsaved buffers first and invalidate dependent roots.

### 005 • Prove each capability independently

Advertise only tested features. Gate M1 on live diagnostics, symbols and reproducible client tests. Follow with evidence-backed hover and completion. Test ca65 against macros and includes before widening the shared interface. Formatting requires original-tool validation and navigation requires scope information. These remain open under the parent issue.
