# Using Lang198x in an editor

Build from the repository root with `cargo build --locked` on stable Rust. Use the absolute path to `target/debug/lang198x-lsp` (add `.exe` on Windows). Neither client requires Studio198x.

## VS Code

1. Run `npm ci --prefix clients --ignore-scripts`. Keep the [AMOS highlighting extension](https://github.com/lang198x/amos/tree/main/editors/vscode) installed. This client contributes no grammars or file types.
2. In user settings, replace the path below. The default covers AMOS text, .ab3 (AmiBlitz 3) and .ca65 (6502). Add assembly suffixes only for projects that use them.
3. Launch a development window from the repository root with `code --extensionDevelopmentPath="$PWD/clients" /path/to/project`. Use a trusted project. Reload the window after configuration changes.

```json
{
  "lang198x.serverPath": "/absolute/path/to/target/debug/lang198x-lsp",
  "lang198x.associations": {
    ".amos.txt": "amos-pro-2.00-observed",
    ".ab3": "amiblitz-3.15.0",
    ".ca65": "ca65:6502",
    ".s": "ca65:65816",
    ".asm": "pasmonext-0.1.3",
    ".sj.asm": "sjasmplus-1.24.0"
  }
}
```

The LANG198X_LSP environment variable overrides the machine setting. One client handles all configured suffixes per window. Disable other Lang198x launchers. If diagnostics are missing, check the Lang198x output channel, executable permissions and case-sensitive suffixes. Use plain text listings only.

## Neovim

Set `LANG198X_LSP` to the same executable or put it on PATH. Add the following to init.lua before opening a file.

```lua
vim.g.lang198x_z80 = 'pasmonext-0.1.3' -- or 'sjasmplus-1.24.0'
vim.g.lang198x_ca65 = 'ca65:6502' -- or 'ca65:65816'
dofile('/absolute/path/to/lsp/clients/nvim.lua')
```

The Neovim example recognises .ab3 and .ca65, and claims .asm for Z80. Narrow the pattern if you edit other dialects. Check attached clients with `:checkhealth vim.lsp`. Use `:lua vim.lsp.buf.document_symbol()` for the outline. Avoid also starting the server through a plugin.

Use the VS Code hover or Neovim’s `vim.lsp.buf.hover()` over a supported word. In a .ca65 listing, change `start: lda #1` to `start: lda #`, then repair it as `finish: lda #2`. Check the label, error clearing and LDA hover. Both automated clients check hover in AMOS, AmiBlitz 3, Z80 and ca65 after an edit, with completion in all four, and signature help in AMOS, Z80 and ca65.

## Reproduce the checks

Open a saved .amos.txt file containing `Score=1`. Remove the value, check the diagnostic, then replace the line with `Bonus=2`. Check that the error disappears and Bonus appears in the outline before saving. Repeat in .asm with `start: nop`, `start: ld a,(` and `finish: nop`.

[The M1 workflow](../.github/workflows/m1.yml) runs this sequence in Neovim 0.11.5 and VS Code 1.105.1 with AMOS highlighting 0.3.1. Both tests verify that the saved files stay unchanged. VS Code runs in a disposable Linux extension host with a virtual display. Its test script is for isolated CI only. The [Actions runs](https://github.com/lang198x/lsp/actions/workflows/m1.yml) record pass or failure by commit.

[The parity test](../tests/stdio.rs) contains twelve original ASCII cases covering valid, invalid, unsupported and dialect-dependent source. The workflow pins the AMOS 0.9.0 and Asm198x 0.0.122 source revisions. To repeat with those builds, set AMOS_CLI and ASM_CLI to absolute executable paths and run:

```sh
cargo test --locked --test stdio corpus_parity -- --ignored --nocapture
cargo test --locked --lib every_form_assembles -- --ignored
```

The second command assembles every form that signature help can show.

Rust and stdio compare source identity, kind, severity, message and both ends of each range. CLI output exposes one-based starts. Asm198x stops on its first error. The test compares only that first error for assembly and maps error to invalid for these malformed operands and separators. Symbol expectations are independent. The normal test suite checks that a one-column displacement fails. Includes, macro expansion, post-lowering errors and native runtime compatibility remain outside these comparisons.
