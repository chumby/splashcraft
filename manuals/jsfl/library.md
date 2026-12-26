# The Library

`doc.library` has all items of a document. An item's name is its whole path, with `/` between
folders: `"buttons/play"`.

```jsfl
var library = fl.getDocumentDOM().library;
library.newFolder("buttons");
library.addNewItem("button", "buttons/play");
library.addNewItem("movie clip", "Ball");

for (var i = 0; i < library.items.length; i++) {
    fl.trace(library.items[i].itemType + " " + library.items[i].name);
}
```

```text?output
folder buttons
movie clip Ball
button buttons/play
```

## Finding and selecting

| Member | Is or does |
|---|---|
| `items` | All items, an array (read only). Don't count on an order |
| `itemExists(name)` | Whether there is one |
| `findItemIndex(name)` | Its place in `items`, or `""` |
| `getItemType([name])` | `"movie clip"`, `"graphic"`, `"button"`, `"folder"`, `"font"`, `"sound"`, `"bitmap"`, `"video"`, `"component"`, `"compiled clip"`, `"undefined"` |
| `getSelectedItems()` | The selected items, an array |
| `selectItem(name [, replace [, select]])` | Selects one. `replace` is `true` if you leave it out; `false` adds to what is selected. With `select` as `false` it is taken out |
| `selectAll()`, `selectNone()` | All, none |

Beware of the first place: `findItemIndex()` gives it as the text `"0"`, and `""` when there is no such
item. Ask `itemExists()` first.

## Changing it

Where a call takes a name last, you can leave it out: it is then about the selected items.

| Call | Does |
|---|---|
| `addNewItem(type, name)` | Makes an empty item |
| `newFolder([path])` | Makes a folder, with those above it that are missing |
| `deleteItem([name])` | Deletes |
| `duplicateItem([name])` | Makes a copy beside it |
| `renameItem(name)` | Renames the selected item; only the last part, without the folder |
| `moveToFolder(folder [, name [, replace]])` | Moves into a folder; `""` is the top. `replace` says whether an item of that name there goes |
| `expandFolder(open [, withInner [, name]])` | Opens or closes a folder in the panel |
| `addItemToDocument(point [, name])` | Puts it on the stage, its middle at the point |
| `editItem([name])` | Opens it for editing |
| `updateItem([name])` | Reads the file it came from again |
| `importEmbeddedSWF(linkage, data [, name])` | Makes a compiled clip from the bytes of a movie |
| `getItemProperty(property)`, `setItemProperty(property, value)` | A property of the selected items |

SplashCraft adds `copyItems(names)`, `cutItems(names)` and `pasteItems()`, which carry items from one
document to another.

## Items

All items have `name`, `itemType` and the calls for data:

| Member | Is or does |
|---|---|
| `name` | The whole path; setting it takes a new last part |
| `itemType` | The type, as above (read only) |
| `addData(name, type, data)`, `getData(name)`, `hasData(name)`, `removeData(name)` | Keep values in the item, as [in a document](document.md#keeping-data-in-a-document) |

### Linkage

These make an item known to scripts and to other movies:

| Property | Is |
|---|---|
| `linkageExportForAS` | Whether scripts can use it. Set this first |
| `linkageExportInFirstFrame` | Whether it loads before the first frame |
| `linkageIdentifier` | The name for `attachMovie()` in ActionScript 2.0 |
| `linkageClassName` | The class |
| `linkageBaseClass` | The class it extends, in ActionScript 3.0 |
| `linkageExportForRS`, `linkageImportForRS`, `linkageURL` | Sharing with other movies while they run: gives, takes, and from which movie |

Naming every clip of a folder for ActionScript is a classic among scripts:

```jsfl
var library = fl.getDocumentDOM().library;
library.newFolder("enemies");
library.addNewItem("movie clip", "enemies/Ant");
library.addNewItem("movie clip", "enemies/Bee");

for (var i = 0; i < library.items.length; i++) {
    var item = library.items[i];
    if (item.itemType == "movie clip" && item.name.indexOf("enemies/") == 0) {
        item.linkageExportForAS = true;
        item.linkageClassName = item.name.split("/").pop();
        fl.trace(item.name + ": " + item.linkageClassName);
    }
}
```

```text?output
enemies/Ant: Ant
enemies/Bee: Bee
```

### Symbols

| Member | Is or does |
|---|---|
| `timeline` | Its timeline: change it without opening the symbol (read only) |
| `symbolType` | `"movie clip"`, `"button"` or `"graphic"` |
| `scalingGrid`, `scalingGridRect` | 9-slice scaling: whether, and the rectangle of the middle |
| `sourceFilePath`, `sourceLibraryName`, `sourceAutoUpdate` | The file and symbol it is taken from, and whether that happens at each publishing |
| `convertToCompiledClip()` | Makes a compiled clip of it |
| `exportSWC(uri)`, `exportSWF(uri)` | Writes it to a file |

### Pictures, sounds, video and fonts

Items that came from a file have `sourceFilePath`, `sourceFileExists`, `sourceFileIsCurrent` and
`fileLastModifiedDate`: where it is, whether it is there and hasn't changed since, and its date.

| Item | Member | Is or does |
|---|---|---|
| Bitmap | `compressionType` | `"photo"` or `"lossless"`; `originalCompressionType` is the file's |
| | `quality`, `useImportedJPEGQuality` | 0 to 100, or -1 for the document's; whether the file's own is kept |
| | `allowSmoothing`, `useDeblocking` | Smoothing |
| | `exportToFile(uri)` | Writes the picture to a file |
| Sound | `compressionType` | `"Default"`, `"ADPCM"`, `"MP3"`, `"Raw"` or `"Speech"`; `originalCompressionType` is the file's |
| | `bitRate`, `quality` | For MP3: `"64 kbps"`...; `"Fast"`, `"Medium"` or `"Best"` |
| | `sampleRate`, `bits` | `"22 kHz"`...; for ADPCM `"4 bit"`... |
| | `convertStereoToMono`, `useImportedMP3Quality` | Whether it is; whether the file's own is kept, which has to be `false` for the others to count |
| | `exportToFile(uri)` | Writes the sound to a file |
| Video | `videoType` | `"embedded video"`, `"linked video"` or `"video"` (read only) |
| | `exportToFLV(uri)` | Writes the video to a file |
| Font | `font`, `size`, `bold`, `italic`, `bitmap` | Which font it is |
| | `embeddedCharacters`, `embedRanges`, `embedVariantGlyphs` | Which letters go into the movie: a text of them, and the numbers of ranges with a vertical bar between |
| | `isDefineFont4Symbol` | Whether it is for the text engine of ActionScript 3.0 |

This sets all pictures to the same quality:

```jsfl?part
var items = fl.getDocumentDOM().library.items;
for (var i = 0; i < items.length; i++) {
    if (items[i].itemType == "bitmap") {
        items[i].compressionType = "photo";
        items[i].useImportedJPEGQuality = false;
        items[i].quality = 80;
    }
}
```
