const vscode = require('vscode')
const path = require('node:path')
const { LanguageClient, TransportKind } = require('vscode-languageclient/node')

let client
exports.activate = async function () {
  const config = vscode.workspace.getConfiguration('lang198x')
  const command = process.env.LANG198X_LSP || config.get('serverPath')
  if (!command) return
  if (!path.isAbsolute(command)) throw new Error('Use an absolute lang198x.serverPath')
  const associations = config.get('associations')
  const documentSelector = Object.keys(associations)
    .filter(suffix => /^\.[a-zA-Z0-9_.-]+$/.test(suffix))
    .map(suffix => ({ scheme: 'file', pattern: '**/*' + suffix }))
  if (!documentSelector.length) return
  client = new LanguageClient('lang198x', 'Lang198x', {
    command, transport: TransportKind.stdio
  }, { documentSelector, initializationOptions: { associations } })
  await client.start()
}
exports.deactivate = () => client?.stop()
