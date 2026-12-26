# The Program

`fl` is the program. Old scripts call it `flash`, which is the same object.

## Documents

```jsfl?empty
fl.createDocument("timeline");
var first = fl.getDocumentDOM();
fl.createDocument("timeline");
fl.trace(fl.documents.length + " " + (fl.getDocumentDOM() == first));
fl.setActiveWindow(first);
fl.trace(fl.getDocumentDOM() == first);
fl.closeAll(false);
fl.trace(fl.getDocumentDOM());
```

```text?output
2 false
true
null
```

| Member | Does |
|---|---|
| `fl.getDocumentDOM()` | The document in front, or `null` |
| `fl.documents` | All open ones, an array (read only) |
| `fl.createDocument([type])` | Makes a new one and gives it: `"timeline"` |
| `fl.openDocument(uri)` | Opens a file and gives the document; an error if it can't |
| `fl.saveDocument(document [, uri])` | Saves it, under another name if you give one; `false` if it has no file yet and you give none |
| `fl.saveDocumentAs(document)` | Asks where to |
| `fl.saveAll()` | Saves all that have a file |
| `fl.closeDocument(document [, ask])`, `fl.closeAll([ask])` | Closes. `ask`, `true` if you leave it out, asks about unsaved changes in the legacy program; `false` gives them up |
| `fl.revertDocument(document)` | Back to what is in the file |
| `fl.publishDocument(uri [, profile])` | Publishes a file without opening it |
| `fl.setActiveWindow(document [, activateFrame])` | Brings one to the front |
| `fl.findDocumentDOM(id)`, `fl.findDocumentIndex(name)` | By its `id`; the places in `fl.documents` of all with this name, an array |
| `fl.selectElement(element, editMode)` | Selects an element wherever it is, and goes to its frame. With `true` it opens the symbol for editing |
| `fl.findObjectInDocByName(name, document)`, `fl.findObjectInDocByType(type, document)` | See below |

In SplashCraft neither close call asks or gives anything up: a document of yours with unsaved changes
stays open.

The two last calls look through all scenes and symbols for instances with a name, or elements of a
type such as `"text"`. They give an array of objects that say where each is: `obj` is the element, and
`keyframe`, `layer`, `timeline` and `parent` lead up from it.

```jsfl
var doc = fl.getDocumentDOM();
doc.addNewText({left: 10, top: 10, right: 110, bottom: 30}, "Hello");
doc.setElementProperty("textType", "dynamic");
doc.selection[0].name = "greeting_txt";

var found = fl.findObjectInDocByName("greeting_txt", doc);
fl.trace(found.length + " " + found[0].obj.getTextString() + " " + found[0].layer.name);
```

```text?output
1 Hello Layer 1
```

## Scripts

| Member | Does |
|---|---|
| `fl.runScript(uri [, function [, argument, ...]])` | Runs a file, then a function in it if you name one, and gives what that returns |
| `fl.openScript(uri [, type, className])` | Opens a file for editing; with `null` a new one of a type: `"AS"`, `"AS3_CLASS"`, `"AS3_INTERFACE"`, `"JSFL"` |
| `fl.quit([ask])` | Ends the program; `false` gives up all unsaved changes |

`fl.runScript()` runs the whole file each time, also the lines outside its functions. What it declares
is there for your script afterwards.

## About the program

| Property, read only | Is |
|---|---|
| `fl.version` | `"MAC 11,5,0,0"` in the legacy program, `"SPLASHCRAFT 0,1,0,0"` in SplashCraft: the system, then the version |
| `fl.languageCode` | `"en_US"` |
| `fl.configURI`, `fl.configDirectory` | The folder of the settings, as URI and as path |
| `fl.scriptURI` | The script that runs |
| `fl.createNewDocList`, `fl.createNewDocListType` | What *File > New* offers, and the kind of file of each |
| `fl.createNewTemplateList` | The templates |
| `fl.mruRecentFileList`, `fl.mruRecentFileListType` | The files opened last |
| `fl.installedPlayers` | The players that can be published for: objects with `name`, `version`, `minASVersion`, `maxASVersion` |

| Call | Gives |
|---|---|
| `fl.isFontInstalled(name)` | Whether the computer has a font |
| `fl.getAppMemoryInfo(type)` | How much memory the program uses, in bytes; `type` is a number from 0. Only on Windows in the legacy program |
| `fl.mapPlayerURL(uri)` | A URI for a movie's script, in the encoding the player wants |

## Settings

These can be set, and stay set after the script:

| Property | Is |
|---|---|
| `fl.objectDrawingMode` | Whether drawing makes drawing objects |
| `fl.contactSensitiveSelection` | Whether a rectangle of the Selection tool also takes what it only touches |
| `fl.packagePaths` | Folders of ActionScript 2.0 classes, with `;` between |
| `fl.as3PackagePaths`, `fl.sourcePath` | Folders of ActionScript 3.0 classes: the older and the newer name |
| `fl.libraryPath`, `fl.externalLibraryPath` | Folders of SWC files, and of those that aren't put into the movie |
| `fl.flexSDKPath` | The folder of the Flex SDK |
| `fl.publishCacheEnabled`, `fl.publishCacheDiskSizeMax`, `fl.publishCacheMemorySizeMax`, `fl.publishCacheMemoryEntrySizeLimit` | What the program keeps so that publishing goes faster the next time |

`fl.resetPackagePaths()` and `fl.resetAS3PackagePaths()` put the paths back as they came;
`fl.clearPublishCache()` empties what was kept.

## Parts of the program

These have members of their own:

| Property | Is |
|---|---|
| `fl.outputPanel`, `fl.compilerErrors` | The panels with text and errors: [Talking to the User](dialogs.md) |
| `fl.actionsPanel` | The Actions panel |
| `fl.componentsPanel`, `fl.presetPanel` | The Components and the Motion Presets panel |
| `fl.swfPanels`, `fl.getSwfPanel(name)` | Panels that are movies: all, and one by name |
| `fl.tools`, `fl.drawingLayer` | For tools of your own |
| `fl.xmlui` | A window of your own that is open |
| `fl.Math` | Calculating with matrices, see below |

| Call | Does |
|---|---|
| `fl.selectTool(name)` | Takes a tool: `"arrow"`, `"text"`, `"rect"`... |
| `fl.reloadTools()`, `fl.reloadEffects()` | Reads the folder of tools anew; the second does nothing any more |
| `fl.clipCopyString(text)` | Puts a text on the clipboard |
| `fl.closeAllPlayerDocuments()` | Closes the windows of *Test Movie* |
| `fl.toggleBreakpoint(uri, line, on)` | Sets or clears a breakpoint in an ActionScript file |
| `fl.showIdleMessage(show)` | Whether the program says that a script takes long |
| `fl.exportPublishProfileString(uri [, profile])` | The publish settings of a file, as XML |

## Events

`fl.addEventListener(type, function)` calls a function whenever something happens, also after the
script has ended, and gives a number. `fl.removeEventListener(type, number)` stops it; without the
number, SplashCraft stops all of that type that the script added.

| Type | When |
|---|---|
| `"documentNew"`, `"documentOpened"`, `"documentClosed"` | A document was made, opened, closed |
| `"documentChanged"` | Another one is in front |
| `"layerChanged"`, `"frameChanged"` | Another layer or frame is current |
| `"mouseMove"` | The pointer moved over the stage |

The function gets nothing: ask `fl.getDocumentDOM()` what is there now. An error in it isn't
reported.

```jsfl
fl.addEventListener("frameChanged", function () {
    fl.trace("frame " + fl.getDocumentDOM().getTimeline().currentFrame);
});
fl.getDocumentDOM().getTimeline().insertFrames(9);
fl.getDocumentDOM().getTimeline().currentFrame = 4;
```

```text?output
frame 8
frame 4
```

## Matrices

A matrix is an object with `a`, `b`, `c`, `d`, `tx` and `ty`, as an element's `matrix`.

| Call | Gives |
|---|---|
| `fl.Math.concatMatrix(first, second)` | Both, one after the other |
| `fl.Math.invertMatrix(matrix)` | The one that undoes it |
| `fl.Math.pointDistance(point, point)` | How far apart two points are |

```jsfl
var move = {a: 1, b: 0, c: 0, d: 1, tx: 5, ty: 0};
var grow = {a: 2, b: 0, c: 0, d: 2, tx: 0, ty: 0};
fl.trace(fl.Math.concatMatrix(move, grow).tx);
fl.trace(fl.Math.concatMatrix(grow, move).tx);
fl.trace(fl.Math.pointDistance({x: 0, y: 0}, {x: 3, y: 4}));
```

```text?output
10
5
5
```
