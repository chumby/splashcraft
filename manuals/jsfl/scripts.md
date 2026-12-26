# Scripts

A script is a text file whose name ends in `.jsfl`. It begins with one of two objects: `fl`, the
program, or the document in front, `fl.getDocumentDOM()`.

```jsfl
var doc = fl.getDocumentDOM();
doc.addNewRectangle({left: 20, top: 20, right: 120, bottom: 80}, 10);
doc.selectAll();
doc.convertToSymbol("movie clip", "Box", "center");
fl.trace(doc.library.items.length + " item, " + doc.selection[0].libraryItem.name);
```

```text?output
1 item, Box
```

## Running one

| How | |
|---|---|
| The *Commands* menu | Has every script in the *Commands* folder of the settings |
| The Scripts panel | Edits scripts; *Run Script* runs the one in front |
| `fl.runScript()` | From another script |
| `MMExecute()` | From a movie in a panel |

What you do by hand is in the History panel, and *Save As Command* there makes a script of the steps
you select. That is the quickest way to find out what a call is named. Everything a script did to a document can be undone.

If no document is open, `fl.getDocumentDOM()` is `null`. Nearly every script begins with that question:

```jsfl?empty
if (fl.getDocumentDOM() == null) {
    fl.trace("Open a document first.");
}
```

```text?output
Open a document first.
```

## The language

JSFL is JavaScript, with `Array`, `String`, `Math`, `Date`, regular expressions and the rest, but
nothing of a browser: no `window`, no `document`, no `setTimeout`. The legacy program has the
JavaScript of about 2005, with E4X, the XML of ActionScript 3.0. SplashCraft also knows today's:

```jsfl
var list = <list><item id="a"/><item id="b"/></list>;
fl.trace(list.item.length(), list.item[1].@id);

var names = ["one", "two"].map(n => n.toUpperCase());
fl.trace(names.join(" "));
```

```text?output
2
ONE TWO
```

`fl.trace()` writes only its first argument: put texts together with `+`. For scripts that also have to run in the legacy program, keep to `var` and `function`; it has no `JSON`
either.

## Places of files

Files are given as URIs, on every system alike: `file:///C|/movies/a.fla` or
`file:///C:/movies/a.fla`, `file:///Users/me/a.fla`. Spaces are `%20`. [Files and Folders](files.md) has
the calls that turn a path into one.

| Property | Is |
|---|---|
| `fl.scriptURI` | The script that runs now: the way to files beside it |
| `fl.configURI` | The folder of the settings |

```jsfl?part
var folder = fl.scriptURI.substring(0, fl.scriptURI.lastIndexOf("/") + 1);
fl.runScript(folder + "tools.jsfl");
```

## Colors, points and rectangles

These come up everywhere:

| | |
|---|---|
| A color | `"#FF8000"`, with transparency `"#FF800080"`, or a number `0xFF8000` |
| A point | `{x: 10, y: 20}` |
| A rectangle | `{left: 0, top: 0, right: 100, bottom: 50}`: the sides, not width and height |

Lengths are pixels, angles degrees. Frames, layers, scenes and items are counted from 0, though the
program shows frames from 1.

## Errors

An error ends the script, and the Output panel says what it was. What was already done stays done, and
can be undone. `try` catches an error:

```jsfl
var doc = fl.getDocumentDOM();
try {
    doc.frameRate = 500;
} catch (e) {
    fl.trace("" + e);
}
fl.trace(doc.frameRate);
```

```text?output
document.frameRate: between 0.01 and 120
24
```

Take the error as text, as here: not every one is an `Error` with a `message`.

Reading a property that doesn't exist gives `undefined`, and setting one does nothing: a wrong
name is not an error. In the legacy program some errors can't be caught, and end the script.

## Changing many things

A script sees the document as it is: each change is there for the next line. Things a call returned
stay valid as long as they exist.

Arrays such as `selection`, `layers`, `frames` and `elements` are made when you ask for them. When
you delete while going through one, go backwards:

```jsfl
var timeline = fl.getDocumentDOM().getTimeline();
timeline.addNewLayer("old 1");
timeline.addNewLayer("keep");
timeline.addNewLayer("old 2");
for (var i = timeline.layers.length - 1; i >= 0; i--) {
    if (timeline.layers[i].name.indexOf("old") == 0) {
        timeline.deleteLayer(i);
    }
}
fl.trace(timeline.layers.length + " " + timeline.layers[0].name);
```

```text?output
2 keep
```
