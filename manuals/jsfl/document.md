# Documents

A document is what `fl.getDocumentDOM()` gives: the file in front, with its scenes, library and
settings. [The Program](fl.md#documents) opens, saves and closes documents;
[Drawing and Selecting](drawing.md) has the calls that work on the stage.

```jsfl
var doc = fl.getDocumentDOM();
doc.width = 320;
doc.height = 240;
doc.frameRate = 30;
doc.backgroundColor = "#336699";
fl.trace(doc.width + " x " + doc.height + ", " + doc.frameRate + ", " + doc.backgroundColor);
```

```text?output
320 x 240, 30, #336699
```

## Properties

| Property | Is |
|---|---|
| `name` | The file's name, read only |
| `path`, `pathURI` | Where the file is, as path and URI; `undefined` before it is saved (read only) |
| `id` | A number of its own while it is open (read only) |
| `width`, `height` | The size of the stage in whole pixels, up to 2880 |
| `frameRate` | Frames a second, 0.01 to 120 |
| `backgroundColor` | The color of the stage |
| `library` | [The library](library.md) |
| `timelines` | The scenes' timelines, an array |
| `currentTimeline` | The place in it of the scene shown |
| `selection` | What is selected: [Drawing and Selecting](drawing.md#selecting) |
| `zoomFactor` | How large the stage is shown; 1 is 100% |
| `screenOutline`, `allowScreens()` | From the time of documents with screens, which are gone: `undefined` and `false` |
| `viewMatrix` | From the symbol being edited to the stage, a matrix (read only) |
| `livePreview` | Whether components show themselves on the stage |
| `accName`, `description`, `silent`, `forceSimple`, `autoLabel` | What a screen reader is told about the movie |

A width of 0 keeps the old size, and one that is too large becomes 2880.

## Scenes

`doc.getTimeline()` is the timeline shown now: a scene's, or that of the symbol being edited.

| Call | Does |
|---|---|
| `addNewScene([name])` | Adds a scene after the one shown and goes there |
| `duplicateScene()`, `deleteScene()` | The scene shown. The last one can't be deleted: `false` |
| `renameScene(name)` | Renames the scene shown |
| `reorderScene(from, to)` | Moves the scene at one place before the one at another; -1 for `to` moves it to the end |
| `editScene(index)` | Goes to a scene |

```jsfl
var doc = fl.getDocumentDOM();
doc.addNewScene("Game");
doc.addNewScene("End");
doc.reorderScene(2, 0);
var names = [];
for (var i = 0; i < doc.timelines.length; i++) {
    names.push(doc.timelines[i].name);
}
fl.trace(names.join(", "));
```

```text?output
End, Scene 1, Game
```

## Editing a symbol

| Call | Does |
|---|---|
| `canEditSymbol()` | Whether *Edit Symbols* is available at all. It says nothing about the selection |
| `enterEditMode([how])` | Opens the selected symbol: `"inPlace"`, or `"newWindow"` |
| `exitEditMode()` | Back out, one level |
| `library.editItem(name)` | Opens a symbol of the library |

You rarely need these. A symbol's timeline can be changed without opening it, through
`item.timeline`, see [The Library](library.md).

## The version to publish for

| Member | Does |
|---|---|
| `getPlayerVersion()`, `setPlayerVersion(version)` | The player: `"FlashPlayer10.2"`, `"8"`. `false` if there is no such player |
| `asVersion` | 1, 2 or 3: the version of ActionScript |
| `docClass` | The document class of ActionScript 3.0 |
| `sourcePath`, `libraryPath`, `externalLibraryPath` | Folders of classes and SWC files for this document |
| `as3ExportFrame` | The frame the classes load in |
| `as3AutoDeclare` | Whether instances on the stage are declared for you |
| `as3StrictMode`, `as3WarningsMode`, `as3Dialect` | How strictly the compiler looks; `"AS3"` or `"ES"` |

## Keeping data in a document

A script can keep values in the file, for instance the settings it was run with last time:

| Call | Does |
|---|---|
| `addDataToDocument(name, type, data)` | Keeps a value. `type` is `"integer"`, `"double"`, `"string"`, `"integerArray"`, `"doubleArray"` or `"byteArray"` |
| `getDataFromDocument(name)` | The value; 0 if there is none |
| `documentHasData(name)` | Whether there is one |
| `removeDataFromDocument(name)` | Removes it |

```jsfl
var doc = fl.getDocumentDOM();
doc.addDataToDocument("sizes", "integerArray", [16, 32, 48]);
fl.trace(doc.documentHasData("sizes") + " " + doc.getDataFromDocument("sizes")[1]);
```

```text?output
true 32
```

The movie doesn't get to see it.
