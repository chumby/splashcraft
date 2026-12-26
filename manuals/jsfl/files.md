# Files and Folders

`FLfile` reads and writes text files and looks after folders. All its calls take URIs, see
[Scripts](scripts.md#places-of-files). When something can't be done they don't throw an error but
give `false` or nothing: look at what comes back.

```jsfl
var folder = "file:///work/notes";
FLfile.createFolder(folder);
FLfile.write(folder + "/list.txt", "one\n");
FLfile.write(folder + "/list.txt", "two\n", "append");

var lines = FLfile.read(folder + "/list.txt").split("\n");
fl.trace(lines.length + " " + lines[1]);
fl.trace(FLfile.listFolder(folder).join());
```

```text?output
3 two
list.txt
```

| Call | Does |
|---|---|
| `FLfile.read(uri)` | The whole text. If there is no such file, SplashCraft gives `undefined` |
| `FLfile.write(uri, text [, "append"])` | Writes the text over the file, or after what is in it; `false` if it can't. The folder has to be there |
| `FLfile.exists(uri)`, `fl.fileExists(uri)` | Whether there is such a file or folder |
| `FLfile.copy(from, to)` | Copies a file; `false` if `to` is already there |
| `FLfile.remove(uri)` | Deletes a file, or **a folder with all that is in it**, for good and without asking |
| `FLfile.createFolder(uri)` | Makes a folder, with those above it; `true` too if it is there already |
| `FLfile.listFolder(uri [, kind])` | The names in it, an array: `"files"`, `"directories"` or both |
| `FLfile.getSize(uri)` | How many bytes; 0 if it isn't there |
| `FLfile.getAttributes(uri)` | Letters: `D` a folder, `R` read only, `H` hidden, `S` of the system, `A` to be archived; `""` for an ordinary file |
| `FLfile.setAttributes(uri, letters)` | Sets them: `R` makes it read only, `W` lets it be written again; `N` clears all |
| `FLfile.getCreationDateObj(uri)`, `FLfile.getModificationDateObj(uri)` | When it was made and changed, as `Date` |
| `FLfile.getCreationDate(uri)`, `FLfile.getModificationDate(uri)` | The same as eight hexadecimal digits, which can only be compared; `"00000000"` if it isn't there |
| `FLfile.platformPathToURI(path)`, `FLfile.uriToPlatformPath(uri)` | Between a system's path and a URI |

Files are read and written as UTF-8. The last part of the URI for `listFolder()` can be a mask:

```jsfl
var folder = "file:///work/";
FLfile.write(folder + "a.fla", "");
FLfile.write(folder + "b.txt", "");
FLfile.createFolder(folder + "old");
fl.trace(FLfile.listFolder(folder + "*.fla", "files"));
fl.trace(FLfile.listFolder(folder, "directories"));
```

```text?output
a.fla
old
```

## All files of a folder

With these calls a script can go through many movies:

```jsfl?part
var folder = fl.browseForFolderURL("Folder with the movies");
if (folder) {
    var names = FLfile.listFolder(folder + "/*.fla", "files");
    for (var i = 0; i < names.length; i++) {
        fl.openDocument(folder + "/" + names[i]);
        fl.getDocumentDOM().publish();
        fl.getDocumentDOM().close(false);
    }
}
```

## Asking for a file

| Call | Gives |
|---|---|
| `fl.browseForFileURL(kind [, title])` | The file the user picks, or `null`. `"open"` for one that is there, `"save"` for a new name, `"select"` as `"open"` |
| `fl.browseForFolderURL([title])` | A folder, or `null` |
