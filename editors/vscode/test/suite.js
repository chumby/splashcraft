// Integration check, run inside VS Code (see README): opens SPLASHCRAFT_TEST_FILE, waits
// for SplashCraft's diagnostics and outline, and writes what came to SPLASHCRAFT_TEST_OUT.
'use strict';
const vscode = require('vscode');
const fs = require('fs');

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function run() {
  const file = process.env.SPLASHCRAFT_TEST_FILE;
  const outFile = process.env.SPLASHCRAFT_TEST_OUT;
  const result = { file, language: null, connected: false, diagnostics: [], symbols: [] };
  try {
    const doc = await vscode.workspace.openTextDocument(file);
    await vscode.window.showTextDocument(doc);
    result.language = doc.languageId;
    const ext = vscode.extensions.getExtension('splashcraft.splashcraft-actionscript');
    const api = ext && (ext.isActive ? ext.exports : await ext.activate());
    for (let i = 0; i < 100; i++) {
      result.connected = !!(api && api.isConnected());
      const d = vscode.languages.getDiagnostics(doc.uri).filter((x) => x.source === 'SplashCraft');
      if (result.connected && d.length) {
        result.diagnostics = d.map((x) => ({ line: x.range.start.line + 1, message: x.message }));
        break;
      }
      await sleep(200);
    }
    const syms = await vscode.commands.executeCommand('vscode.executeDocumentSymbolProvider', doc.uri);
    result.symbols = (syms || []).map((s) => s.name);
    // An edit that fixes the error clears it.
    const editor = vscode.window.activeTextEditor;
    const bad = doc.getText().indexOf('var x = ;');
    if (bad >= 0) {
      await editor.edit((e) => e.replace(new vscode.Range(doc.positionAt(bad), doc.positionAt(bad + 9)), 'var x = 1;'));
      for (let i = 0; i < 50; i++) {
        await sleep(100);
        if (!vscode.languages.getDiagnostics(doc.uri).some((x) => x.source === 'SplashCraft')) {
          result.clearedAfterFix = true;
          break;
        }
      }
      await vscode.commands.executeCommand('workbench.action.files.revert');
    }
  } catch (e) {
    result.error = String(e && e.stack || e);
  }
  fs.writeFileSync(outFile, JSON.stringify(result, null, 2));
}

module.exports = { run };
