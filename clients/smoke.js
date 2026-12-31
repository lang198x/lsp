const assert = require('node:assert/strict')
const fs = require('node:fs')
const path = require('node:path')
const vscode = require('vscode')

async function until(description, check) {
  const deadline = Date.now() + 20000
  do {
    if (await check()) return
    await new Promise(resolve => setTimeout(resolve, 100))
  } while (Date.now() < deadline)
  throw new Error('Timed out waiting for ' + description)
}

exports.run = async function () {
  console.log('Testing VS Code ' + vscode.version)
  await vscode.extensions.getExtension('lang198x.lang198x-client').activate()
  for (const [name, initial, broken, fixed, symbol, word, use] of [
    ['demo.amos.txt', 'Score=1', 'Score=', 'Bonus=2:Print Bonus', 'Bonus', 'Print', 'Ink 1,Bon'],
    ['demo.asm', 'start: nop', 'start: ld a,(', 'finish: ld a,1', 'finish', 'ld', ' ld hl,fin'],
    ['demo.ca65', 'start: lda #1', 'start: lda #', 'finish: lda #2', 'finish', 'lda', ' lda fin'],
    ['demo.ab3', '.start:NPrint 1', '.start:NPrint (', '.finish:NPrint 2', 'finish', 'NPrint', 'Goto fin']
  ]) {
    const file = path.join(process.env.LANG198X_SMOKE_DIR, name)
    fs.writeFileSync(file, initial, { flag: 'wx' })
    const doc = await vscode.workspace.openTextDocument(file)
    const editor = await vscode.window.showTextDocument(doc)
    if (name.endsWith('.txt')) assert.equal(doc.languageId, 'amos')
    const replace = text => editor.edit(e => e.replace(doc.lineAt(0).range, text))
    const diagnostics = () => vscode.languages.getDiagnostics(doc.uri)
      .filter(d => d.source === 'lang198x')
    assert(await replace(broken))
    await until(name + ' diagnostic', () => diagnostics().some(d => d.code === 'invalid'))
    assert(await replace(fixed))
    await until(name + ' repair', () => diagnostics().length === 0)
    await until(name + ' outline', async () => {
      const items = await vscode.commands.executeCommand('vscode.executeDocumentSymbolProvider', doc.uri)
      return items?.some(item => item.name === symbol && doc.getText(item.selectionRange) === symbol)
    })
    await until(name + ' hover', async () => {
      const position = new vscode.Position(0, fixed.indexOf(word))
      const hits = await vscode.commands.executeCommand('vscode.executeHoverProvider', doc.uri, position)
      return hits?.some(hit => hit.range && doc.getText(hit.range) === word &&
        hit.contents.some(part => part.value?.includes('Source:')))
    })
    const typing = fixed + '\n' + use
    assert(await editor.edit(e => e.insert(doc.lineAt(0).range.end, '\n' + use)))
    assert.equal(doc.getText(), typing)
    const end = doc.lineAt(1).range.end
    const typed = symbol.slice(0, 3)
    await until(name + ' completion', async () => {
      const list = await vscode.commands.executeCommand('vscode.executeCompletionItemProvider', doc.uri, end)
      const range = list?.items.filter(item => item.label === symbol)
        .map(item => item.range?.replacing ?? item.range).find(Boolean)
      return range && doc.getText(range) === typed
    })
    const [starts, active] = {
      'demo.amos.txt': ['Ink number', 1], 'demo.asm': ['LD BC', 1], 'demo.ca65': ['LDA address', 0]
    }[name] ?? []
    if (starts) {
      await until(name + ' signature help', async () => {
        const help = await vscode.commands.executeCommand('vscode.executeSignatureHelpProvider', doc.uri, end, ',')
        const form = help?.signatures[help.activeSignature]
        return form?.label.startsWith(starts) && help.activeParameter === active && form.parameters.length > active
      })
    }
    console.log(name + ' completion passed')
    assert(doc.isDirty)
    assert.equal(fs.readFileSync(file, 'utf8'), initial)
    console.log(name + ' unsaved repair, outline and hover passed')
    await vscode.commands.executeCommand('workbench.action.revertAndCloseActiveEditor')
  }
  fs.writeFileSync(path.join(process.env.LANG198X_SMOKE_DIR, 'passed'), vscode.version)
}
