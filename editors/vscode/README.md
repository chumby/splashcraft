# SplashCraft ActionScript for VS Code

Opens `.as` and `.asc` files as ActionScript, colours them, and connects to SplashCraft's
language server, so the files get SplashCraft's syntax checks (the parsers it publishes with)
as you type, and an outline (functions, getters and setters, classes) in the Outline view and
*Go to Symbol* (Ctrl+Shift+O).

An `.as` file is checked as ActionScript 3.0 when it starts with `package`, else as 2.0.

## Setup

1. In SplashCraft, open Edit > Preferences and tick *Language server* (port 6016 by
   default). To have SplashCraft open scripts in VS Code too, choose *Edit scripts in
   another program* and enter `code` (or `code --goto %f`).
2. Install the extension: `code --install-extension splashcraft-actionscript-0.1.1.vsix`.
   To build the `.vsix` from this folder, run `python3 build-vsix.py` (it writes
   `target/vscode/`; there are no npm dependencies).
3. Open an `.as` file. The status bar shows **✓ SplashCraft** while connected; click it to
   reconnect. The client retries every five seconds while SplashCraft isn't running. It
   works in VS Code's Restricted Mode too: it only reads the open files and talks to
   SplashCraft on this computer.

Settings: `splashcraft.lsp.host` (default `127.0.0.1`) and `splashcraft.lsp.port`
(default `6016`, to match SplashCraft's preference). The *SplashCraft* output channel logs
the connection.

## Testing

`test/suite.js` runs inside VS Code against a running SplashCraft (language server on):

```sh
SPLASHCRAFT_TEST_FILE=/path/Ball.as SPLASHCRAFT_TEST_OUT=/tmp/result.json \
code --user-data-dir /tmp/vsc-test --extensionDevelopmentPath "$PWD" \
     --extensionTestsPath "$PWD/test/suite.js"
```

It writes the file's language, whether the client connected, the diagnostics and symbols it
got, and whether fixing the file cleared them.
