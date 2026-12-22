// SplashCraft ActionScript for VS Code: a small Language Server Protocol client for
// SplashCraft's language server (Edit > Preferences > Language server), which listens on
// TCP (127.0.0.1:6016 by default). It sends the open ActionScript files (full text on each
// change) and shows the server's syntax errors and outline. No dependencies beyond VS Code.
'use strict';

const vscode = require('vscode');
const net = require('net');

let client;

function activate(context) {
  client = new Client();
  context.subscriptions.push(client);
  context.subscriptions.push(
    vscode.commands.registerCommand('splashcraft.reconnect', () => client.reconnect())
  );
  client.start();
  // For tests and other extensions: whether the server is connected.
  return { isConnected: () => client.ready };
}

function deactivate() {
  if (client) client.dispose();
}

function toRange(r) {
  return new vscode.Range(r.start.line, r.start.character, r.end.line, r.end.character);
}

class Client {
  constructor() {
    this.out = vscode.window.createOutputChannel('SplashCraft');
    this.diags = vscode.languages.createDiagnosticCollection('splashcraft');
    this.status = vscode.window.createStatusBarItem(vscode.StatusBarAlignment.Left, 0);
    this.status.command = 'splashcraft.reconnect';
    this.socket = null;
    this.ready = false;
    this.disposed = false;
    this.nextId = 1;
    this.pending = new Map();
    this.opened = new Set();
    this.buf = Buffer.alloc(0);
    this.timer = null;
    this.subs = [
      vscode.workspace.onDidOpenTextDocument((d) => this.open(d)),
      vscode.workspace.onDidChangeTextDocument((e) => this.change(e.document)),
      vscode.workspace.onDidCloseTextDocument((d) => this.close(d)),
      vscode.workspace.onDidSaveTextDocument((d) => this.save(d)),
      vscode.workspace.onDidChangeConfiguration((e) => {
        if (e.affectsConfiguration('splashcraft.lsp')) this.reconnect();
      }),
      vscode.languages.registerDocumentSymbolProvider(
        { language: 'actionscript' },
        { provideDocumentSymbols: (doc) => this.symbols(doc) }
      ),
    ];
  }

  log(text) {
    this.out.appendLine(`[${new Date().toLocaleTimeString()}] ${text}`);
  }

  setStatus(state) {
    const cfg = this.config();
    if (state === 'connected') {
      this.status.text = '$(check) SplashCraft';
      this.status.tooltip = `Connected to SplashCraft's language server at ${cfg.host}:${cfg.port}`;
    } else if (state === 'connecting') {
      this.status.text = '$(sync~spin) SplashCraft';
      this.status.tooltip = `Connecting to ${cfg.host}:${cfg.port}…`;
    } else {
      this.status.text = '$(debug-disconnect) SplashCraft';
      this.status.tooltip =
        `SplashCraft's language server isn't reachable at ${cfg.host}:${cfg.port}. ` +
        'Start SplashCraft and turn the server on in Edit > Preferences. Click to retry.';
    }
    this.status.show();
  }

  config() {
    const c = vscode.workspace.getConfiguration('splashcraft.lsp');
    return { host: c.get('host', '127.0.0.1'), port: c.get('port', 6016) };
  }

  start() {
    if (this.disposed) return;
    const { host, port } = this.config();
    this.setStatus('connecting');
    const s = net.createConnection({ host, port });
    this.socket = s;
    this.buf = Buffer.alloc(0);
    s.on('connect', async () => {
      this.log(`Connected to ${host}:${port}`);
      try {
        const r = await this.request('initialize', {
          processId: process.pid,
          clientInfo: { name: 'VS Code', version: vscode.version },
          rootUri: null,
          capabilities: {},
        });
        this.log(`Server: ${JSON.stringify(r && r.serverInfo)}`);
        this.notify('initialized', {});
        this.ready = true;
        this.setStatus('connected');
        for (const d of vscode.workspace.textDocuments) this.open(d);
      } catch (e) {
        this.log(`initialize failed: ${e.message}`);
      }
    });
    s.on('data', (b) => this.onData(b));
    s.on('error', (e) => this.log(`Connection: ${e.message}`));
    s.on('close', () => this.closed(s));
  }

  /// The connection `s` ended: forget its state and try again in five seconds.
  closed(s) {
    if (s !== this.socket) return;
    this.socket = null;
    this.ready = false;
    this.opened.clear();
    for (const p of this.pending.values()) p.reject(new Error('connection closed'));
    this.pending.clear();
    this.diags.clear();
    this.setStatus('offline');
    if (!this.disposed) {
      clearTimeout(this.timer);
      this.timer = setTimeout(() => this.start(), 5000);
    }
  }

  reconnect() {
    clearTimeout(this.timer);
    const s = this.socket;
    if (s) {
      this.closed(s);
      clearTimeout(this.timer);
      s.destroy();
    }
    this.start();
  }

  onData(b) {
    this.buf = Buffer.concat([this.buf, b]);
    for (;;) {
      const end = this.buf.indexOf('\r\n\r\n');
      if (end < 0) return;
      const head = this.buf.subarray(0, end).toString('ascii');
      const m = /content-length:\s*(\d+)/i.exec(head);
      const len = m ? parseInt(m[1], 10) : 0;
      if (this.buf.length < end + 4 + len) return;
      const body = this.buf.subarray(end + 4, end + 4 + len).toString('utf8');
      this.buf = this.buf.subarray(end + 4 + len);
      let msg;
      try {
        msg = JSON.parse(body);
      } catch (e) {
        this.log(`Bad message: ${e.message}`);
        continue;
      }
      this.onMessage(msg);
    }
  }

  onMessage(m) {
    if (!m.method && m.id !== undefined) {
      const p = this.pending.get(m.id);
      if (p) {
        this.pending.delete(m.id);
        if (m.error) p.reject(new Error(m.error.message));
        else p.resolve(m.result);
      }
      return;
    }
    if (m.method === 'textDocument/publishDiagnostics') {
      const uri = vscode.Uri.parse(m.params.uri);
      const list = (m.params.diagnostics || []).map((d) => {
        const sev =
          d.severity === 1
            ? vscode.DiagnosticSeverity.Error
            : d.severity === 2
              ? vscode.DiagnosticSeverity.Warning
              : vscode.DiagnosticSeverity.Information;
        const x = new vscode.Diagnostic(toRange(d.range), d.message, sev);
        x.source = 'SplashCraft';
        return x;
      });
      this.diags.set(uri, list);
    }
  }

  send(m) {
    if (!this.socket) return;
    const b = Buffer.from(JSON.stringify(m), 'utf8');
    this.socket.write(`Content-Length: ${b.length}\r\n\r\n`);
    this.socket.write(b);
  }

  request(method, params) {
    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
      this.send({ jsonrpc: '2.0', id, method, params });
    });
  }

  notify(method, params) {
    this.send({ jsonrpc: '2.0', method, params });
  }

  wanted(d) {
    return d.languageId === 'actionscript' && (d.uri.scheme === 'file' || d.uri.scheme === 'untitled');
  }

  open(d) {
    if (!this.ready || !this.wanted(d)) return;
    const uri = d.uri.toString();
    if (this.opened.has(uri)) return;
    this.opened.add(uri);
    this.notify('textDocument/didOpen', {
      textDocument: { uri, languageId: 'actionscript', version: d.version, text: d.getText() },
    });
  }

  change(d) {
    const uri = d.uri.toString();
    if (!this.ready || !this.opened.has(uri)) return;
    this.notify('textDocument/didChange', {
      textDocument: { uri, version: d.version },
      contentChanges: [{ text: d.getText() }],
    });
  }

  close(d) {
    const uri = d.uri.toString();
    this.diags.delete(d.uri);
    if (!this.ready || !this.opened.has(uri)) return;
    this.opened.delete(uri);
    this.notify('textDocument/didClose', { textDocument: { uri } });
  }

  save(d) {
    const uri = d.uri.toString();
    if (!this.ready || !this.opened.has(uri)) return;
    this.notify('textDocument/didSave', { textDocument: { uri }, text: d.getText() });
  }

  async symbols(doc) {
    if (!this.ready) return [];
    this.open(doc);
    try {
      const list = await this.request('textDocument/documentSymbol', {
        textDocument: { uri: doc.uri.toString() },
      });
      // LSP's symbol kinds count from 1, VS Code's from 0.
      return (list || []).map(
        (s) =>
          new vscode.DocumentSymbol(
            s.name,
            '',
            Math.max(0, (s.kind || 12) - 1),
            toRange(s.range),
            toRange(s.selectionRange || s.range)
          )
      );
    } catch (e) {
      this.log(`documentSymbol: ${e.message}`);
      return [];
    }
  }

  dispose() {
    this.disposed = true;
    clearTimeout(this.timer);
    if (this.socket) this.socket.destroy();
    for (const s of this.subs) s.dispose();
    this.diags.dispose();
    this.status.dispose();
    this.out.dispose();
  }
}

module.exports = { activate, deactivate };
