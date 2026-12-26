# Panels

## The Actions panel

`fl.actionsPanel` is the panel with the script of the selected frame or object.

| Call | Does |
|---|---|
| `getText()`, `setText(text)` | The whole script |
| `hasSelection()`, `getSelectedText()`, `replaceSelectedText(text)` | The part selected |
| `setSelection(start, count)` | Selects characters |
| `getSelection()` | Where the selection is. Only in SplashCraft |
| `getClassForObject(name)` | The class of a variable, as far as the panel knows it |
| `getScriptAssistMode()`, `setScriptAssistMode(on)` | Script Assist |

```jsfl
fl.actionsPanel.setText("stop();");
fl.actionsPanel.setSelection(0, 4);
fl.actionsPanel.replaceSelectedText("play");
fl.trace(fl.getDocumentDOM().getTimeline().layers[0].frames[0].actionScript);
```

```text?output
play();
```

To change many scripts, set `actionScript` of the frames and instances themselves.

## Panels that are movies

A movie in the folder `WindowSWF` of the settings is a panel: it is in the menu *Window > Other Panels*. Its
ActionScript runs JSFL with `MMExecute()`, which gives the value of the last line as text:

```as?part
var count = MMExecute("fl.getDocumentDOM().selection.length");
```

The other way round, a script calls into the movie. `fl.swfPanels` has all panels, and
`fl.getSwfPanel(name)` finds one, or gives `null`:

| Member | Is or does |
|---|---|
| `name`, `path` | Its name and file (read only) |
| `call(request)` | Calls a function the movie gave out with `ExternalInterface.addCallback()`, and gives the answer |
| `setFocus()` | Makes it the one that gets the keys |

`request` is XML:

```jsfl?part
var panel = fl.getSwfPanel("Tools");
panel.call('<invoke name="show" returntype="xml"><arguments><string>Hello</string></arguments></invoke>');
```

The other panels are in the chapters on what they show: the Output panel in
[Talking to the User](dialogs.md#the-output-panel), Components in [Elements](elements.md#components), Motion
Presets in [Motion](motion.md#motion-presets).
