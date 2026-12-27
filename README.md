# Lang198x LSP

A standalone Rust language server for vintage programming languages, with reusable analysis for [Studio198x](https://github.com/studio198x/studio198x) and other hosts. **Editor preview.** Open a text listing to receive live diagnostics and a document outline. The server uses the same analysis for both features and refreshes it on unsaved edits or configuration changes.

| Profile | Outline | Analysis |
| --- | --- | --- |
| AMOS Professional 2.00 | Named assignments, including nested ones | lang198x-amos 0.8.0 checker |
| PasmoNext 0.1.3 and SjASMPlus 1.24.0 | Source labels | lang198x-z80-asm 0.3.74 parser |

## Try it

See [VS Code and Neovim setup, smoke tests and parity coverage](clients/README.md).

Run `cargo build --locked` with stable Rust and point a stdio LSP client at `target/debug/lang198x-lsp`. Use full text synchronisation and UTF-16 positions. Messages are limited to 16 MiB. The process exits successfully after shutdown followed by exit.

Pass this object as `initializationOptions`. To replace it while running, put the full object in `workspace/didChangeConfiguration` under `params.settings.lang198x`.

```json
{
  "associations": { ".asm": "pasmonext-0.1.3" },
  "workspaces": {
    "file:///demo": { "associations": { ".asm": "sjasmplus-1.24.0" } }
  },
  "documents": { "file:///demo/start.asm": "pasmonext-0.1.3" }
}
```

Use exact client URI strings. The longest enclosing workspace URI overrides matching global keys. Document entries win over file suffixes. Suffix matching is case sensitive and the longest suffix wins. Without a mapping, AMOS language IDs (`amos`) and `.amos.txt` use `amos-pro-2.00-observed`. Generic assembly needs a profile. Reserve `.AMOS` for native programs.

Try changing `Score =` to `Score = 10` in an AMOS listing. The missing value error clears and the outline selects `Score`. In an assembly file, try `entry: ld a,1 : nop`. PasmoNext reports the colon and SjASMPlus accepts the second statement. Change the profile without editing the source to see diagnostics refresh.

Invalid source is an error. Unsupported constructs are warnings. The shared syntax API supplies kinds, messages and byte spans. The server uses the kind as the diagnostic code and converts spans to UTF-16. Set `amosExtensions` to a list of names globally or per workspace. The checker currently qualifies no extensions, so a nonempty list produces a compatibility warning. A clean result does not establish runtime compatibility.

Z80 analysis covers the open buffer before expansion. It cannot follow includes, resolve macros, filter inactive branches or check post-lowering values and references. Asm198x can report a different set of errors after those stages. The editor can show multiple parse findings where the assembler stops at the first. Outlines list source occurrences, without scope resolution.

Rust hosts can call `lang198x_analysis::inspect(&source, profile, &[])` directly. For an in-process example see [the host test](tests/host.rs). Run `cargo test --locked --no-default-features` to exercise the library without JSON or a server. The host tests cover the built-in adapters and a caller-supplied adapter. Run `cargo test --locked` for the full suite.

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
