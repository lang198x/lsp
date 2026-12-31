# Lang198x LSP

A standalone Rust language server for vintage programming languages, with reusable analysis for [Studio198x](https://github.com/studio198x/studio198x) and other hosts. **Editor preview.** Open a text listing to receive live diagnostics, a document outline and hover documentation, with completion and signature help as you type. The server uses the same analysis for every feature and refreshes it on unsaved edits or configuration changes.

| Profile | Outline | Analysis |
| --- | --- | --- |
| AMOS Professional 2.00 | Named assignments, including nested ones | lang198x-amos 0.9.0 checker |
| AmiBlitz 3.15.0 and Blitz Basic 2.10 | Labels, procedures, macros, `NEWTYPE`s and constants | lang198x-blitz 0.1.9 parser |
| PasmoNext 0.1.3 and SjASMPlus 1.24.0 | Source labels | lang198x-z80-asm 0.3.77 parser |
| ca65 2.19 | Active source labels | lang198x-ca65 0.0.39 bounded expansion |

## CPU selection and hover

Use `.ca65` for ca65 with a 6502 target. Select another CPU with a profile such as `ca65:65816`. Generic `.asm` still needs an association. For example, hover over JSL in this listing and then over LDA. The first reports 65816 and the second reports 6502.

```asm
.pushcpu
.setcpu "65816"
    jsl $123456
.popcpu
    lda #1
```

The authoritative [Cpu::ALL list](https://github.com/lang198x/ca65/blob/757c8cea93c821536cf97e56c9e3c662b551f3d4/crates/ca65/src/profile.rs) exposes 13 modes, despite the 14 in the original issue. All are selectable. This verifies profile selection only, without claiming backend coverage.

The server never reads files named in source. It handles decimal literal conditions through the front end and stops at unresolved assembler state, includes or packages. It marks partial analysis and omits macro-generated locations that cannot be mapped safely. Expansion limits are 50,000 lines, 2 MiB of expanded text and 32 nested macros. Lowering and linking stay in Asm198x.

Rust hosts can call `Analysis::cpu_at(byte)` on active ca65 lines and `Analysis::hover(byte)` on classified tokens. Ranges are half-open byte offsets in the current snapshot. The server negotiates Markdown or plain text and translates UTF-16 positions. The initial catalogue covers AMOS Print, Wait Key, Cls and End, every Zilog Z80 instruction with SLL and the common Z80 directives, and ca65 LDA, STA, JSL, .byte, .setcpu, .pushcpu and .popcpu. Other tokens return no hover. Summaries describe representative syntax and cite the reference. They make no encoding or timing claims.

## Completion and signature help

Every profile has completion and signature help. If nothing that is listed fits what you have typed, you get no signature, not a guess.

### AMOS

- **Commands and functions:** the server suggests what fits the place. A statement gets commands such as `Screen Open`, and a value gets functions such as `Rnd`. After a value, it offers only the words that can join it to more, such as `Then` or `To`.
- **Names:** variables, procedures, labels and `Def Fn` functions come from the unsaved text. Inside a procedure you see its own names, and what `Shared` and `Global` let in. A variable is suggested once something sets it, such as `=`, `For`, `Dim`, `Input` or `Read`.
- **Signatures:** type `Ink 1,` to see `Ink number, number, number` with the second value marked. The list of commands and their values is AMOS Professional's own.

Nothing is suggested in a comment or a string. A few commands have rules of their own that AMOS's table leaves out, such as `Print`, so they have no signature. The special words of `Channel`, such as `Bob`, are not suggested after its `To`. AMOS splits a name that starts with one of its words: it reads `Top` as `To` and `p`, so names like that are not suggested either.

### Blitz

- **Commands and functions:** you get the ones that your version has, spelled its way. AmiBlitz 3 cares about capitals, so `npr` becomes `NPrint`.
- **Names:** variables, procedures, labels, macros, constants after `#`, and types after a dot. A procedure sees its own variables, and those that `SHARED` lets in. Everything but a label has to be made above the caret, as Blitz reads a program from the top.
- **Signatures:** `LoadBank 1,` shows `LoadBank bank#, filename$` with the second value marked. The names come from AmiBlitz 3's own help. Blitz Basic 2.10 has no such help, so you see types, such as `LoadBank word, text`.

The items of a type, such as `x` in `ship\x`, are not suggested, and neither is 68000 assembly. Words that the compiler handles itself, such as `If`, have no signature.

`.ab3` files use AmiBlitz 3. Choose a version for `.bb` and `.bb2` with `amiblitz-3.15.0` or `blitz-basic-2.10`, and only for files saved as plain text. Most are saved with a number for each command, which an editor cannot show. A finding that depends on a macro, another file or a library is a hint, not an error.

### Z80 and ca65

- **Instructions and directives:** you get the ones that your dialect and CPU have. `savetap` is there for SjASMPlus and not for PasmoNext, and `jsl` appears once `.setcpu` or `.p816` selects the 65816. Type in capitals to get capitals.
- **Operands:** labels, and the registers or conditions that suit the instruction. `jr n` offers `nz` and `nc`, and `lda (ptr),` offers only `y`.
- **Names:** labels, assigned names and macros from the open file. SjASMPlus's `.local` labels and ca65's `@cheap` ones appear only where they can be reached. A name from inside a macro, module, procedure or scope is offered only inside it.

- **Signatures:** `jr nz,` shows `JR NZ | Z | NC | C, address` with the address marked, and `lda (ptr),` shows `LDA (address), Y`. The forms come from [isa198x](https://github.com/isa198x/isa198x), so they follow the CPU. `register` means `A`, `B`, `C`, `D`, `E`, `H` or `L`.

Signatures cover instructions, and not directives or macros. An assembler's own extra forms, such as SjASMPlus's `ld bc,de`, have none. Nor do the Spectrum Next's additions to instructions that the Z80 has too, such as `add hl,a`.

Names from an included file are not suggested, because the server does not read other files. Z80N instructions are not suggested for SjASMPlus, whose profile here is the plain Z80. After a ca65 line that needs an include, the server follows the CPU commands as they come, without deciding any `.if`.

### From Rust

Hosts can call `OutlineAnalysis::completions` and `OutlineAnalysis::signature_help` with the source that was analysed and a byte in it.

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

Try changing `Score =` to `Score = 10` in an AMOS listing. The missing value error clears and the outline selects `Score`. The AMOS outline also lists procedures, `Def Fn` functions, labels, and line numbers. Editors with nested outlines show local symbols under their procedure. In an assembly file, try `entry: ld a,1 : nop`. PasmoNext reports the colon and SjASMPlus accepts the second statement. Change the profile without editing the source to see diagnostics refresh.

Invalid source is an error. Unsupported constructs are warnings. The shared syntax API supplies kinds, messages and byte spans. The server uses the kind as the diagnostic code and converts spans to UTF-16. Set `amosExtensions` to a list of names globally or per workspace. The checker currently qualifies no extensions, so a nonempty list produces a compatibility warning. A clean result does not establish runtime compatibility.

Z80 analysis covers the open buffer before expansion. It cannot follow includes, resolve macros, filter inactive branches or check post-lowering values and references. Asm198x can report a different set of errors after those stages. The editor can show multiple parse findings where the assembler stops at the first. Outlines list source occurrences, without scope resolution.

Rust hosts can call `lang198x_analysis::inspect(&source, profile, &[])` directly. For an in-process example see [the host test](tests/host.rs). Run `cargo test --locked --no-default-features` to exercise the library without JSON or a server. The host tests cover the built-in adapters and a caller-supplied adapter. Run `cargo test --locked` for the full suite.

## Meteor Storm host example

The [finished Meteor Storm checkpoint](https://code198x.com/systems/sinclair-zx-spectrum/assembly/meteor-storm/#build) selects PasmoNext and includes `assets.inc` by its relative name. `pasmonext_project::inspect_project` checks each unsaved buffer with the PasmoNext 0.1.3 parser and returns the same byte ranges and token hover as the standalone Rust adapter, including `CALL` help from the Zilog manual. It reads only the buffers the host supplies.

Give the whole snapshot a new revision whenever either buffer changes. Send the same snapshot to Asm198x. When supplying its report, pass the original code and message and the original file and one-based line. The lesson currently expands includes before assembly and has a map back to the source files. Hosts using Asm198x's named-project JSON can use its resolved span paths. Preserve the original assembler result in either case. A matching report can add an explanation for an undefined symbol and a whole-line source range when the location is usable. The host can show both the explanation and the original error. An older report is ignored, and a current empty report clears earlier build feedback.

The parser alone cannot tell whether an expanded include defines a label or whether the assembler accepts a mnemonic and its operands. Asm198x performs those checks. The host example covers a call through `assets.inc`, an undefined call, a mistyped instruction and a correction. Run `cargo run --locked --no-default-features --example meteor_storm` to exercise that sequence. CI also runs the same example as `wasm32-unknown-unknown` in a WebAssembly runtime. The lesson's JavaScript binding and diagnostic display are tracked in [Code198x #1643](https://github.com/code198x/website/issues/1643).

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
