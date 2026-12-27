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
  for (const [name, initial, broken, fixed, symbol] of [
    ['demo.amos.txt', 'Score=1', 'Score=', 'Bonus=2', 'Bonus'],
    ['demo.asm', 'start: nop', 'start: ld a,(', 'finish: nop', 'finish']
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
    assert(doc.isDirty)
    assert.equal(fs.readFileSync(file, 'utf8'), initial)
    console.log(name + ' unsaved repair and outline passed')
    await vscode.commands.executeCommand('workbench.action.revertAndCloseActiveEditor')
  }
  fs.writeFileSync(path.join(process.env.LANG198X_SMOKE_DIR, 'passed'), vscode.version)
}
