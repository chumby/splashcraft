# Publishing

```jsfl
var doc = fl.getDocumentDOM();
fl.saveDocument(doc, "file:///work/game.fla");
doc.publish();
fl.trace(FLfile.listFolder("file:///work").join(", "));
```

```text?output
game.fla, game.html, game.swf
```

| Call of the document | Does |
|---|---|
| `publish()` | *File > Publish*, with the settings of the document |
| `testMovie([stopAtErrors])`, `testScene()`, `debugMovie([stopAtErrors])` | Publishes and plays: the movie, only the scene shown, with the debugger. SplashCraft has no debugger yet, and tests instead |
| `canTestMovie()`, `canTestScene()` | Whether that can be done now |
| `exportSWF([uri [, currentSettings]])` | Only the movie, to a file. Without `true` for `currentSettings`, the legacy program asks |
| `exportPNG([uri [, currentSettings [, onlyThisFrame]]])` | The frame shown, or all, as pictures |
| `importSWF(uri)` | Brings a movie into the document, onto the current layer |
| `save([ask])`, `saveAndCompact([ask])` | Saves. The second also leaves out what isn't needed |
| `canRevert()`, `revert()` | Whether there is a saved version to go back to; goes back |
| `close([ask])` | Closes. `false` gives up changes in the legacy program; SplashCraft keeps a document of yours with unsaved changes open |

## Profiles

The publish settings can be kept under several names, called profiles:

| Member of the document | Is or does |
|---|---|
| `publishProfiles`, `currentPublishProfile` | The names; the one in use, which can be set |
| `addNewPublishProfile([name])`, `duplicatePublishProfile([name])` | A new one; a copy. It is then in use |
| `renamePublishProfile([name])`, `deletePublishProfile()` | The one in use |
| `exportPublishProfile(uri)`, `importPublishProfile(uri)` | To and from an XML file |
| `exportPublishProfileString([name])`, `importPublishProfileString(xml)` | The same as text |

Single settings have no calls. Take the profile as text, change it, and put it back:

```jsfl
var doc = fl.getDocumentDOM();
var xml = doc.exportPublishProfileString();
xml = xml.replace(/<Quality>\d+<\/Quality>/, "<Quality>60</Quality>");
doc.importPublishProfileString(xml);
fl.trace(doc.exportPublishProfileString().match(/<Quality>\d+/)[0]);
```

```text?output
<Quality>60
```

## Other settings

| Call of the document | Does |
|---|---|
| `getMetadata()`, `setMetadata(xml)` | What the file says about itself, as XMP |
| `getMobileSettings()`, `setMobileSettings(xml)` | Settings for phones |
| `loadCuepointXML(uri)` | Reads the cue points of a video from an XML file: an array of `{name, time, type, parameters}`, the time in seconds |

## Many movies at once

`fl.publishDocument(uri [, profile])` publishes a file without opening it.
[All files of a folder](files.md#all-files-of-a-folder) shows how to go through a folder.
