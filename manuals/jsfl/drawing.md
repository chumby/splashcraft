# Drawing and Selecting

Scripts draw as you do by hand: a shape gets the fill and stroke of the Tools panel, lands on the current
layer and frame, and most calls work on what is selected.

```jsfl
var doc = fl.getDocumentDOM();
doc.setFillColor("#FF8000");
doc.setStroke("#000000", 2, "solid");
doc.addNewRectangle({left: 20, top: 20, right: 120, bottom: 70}, 0);
doc.setSelectionRect({left: 0, top: 0, right: 200, bottom: 100});
doc.group();
doc.moveSelectionBy({x: 100, y: 0});

var box = doc.getSelectionRect();
fl.trace(box.left + " to " + box.right);
```

```text?output
120 to 220
```

## New things

| Call | Draws |
|---|---|
| `addNewRectangle(rectangle, roundness [, noFill [, noStroke]])` | A rectangle; `roundness` rounds the corners |
| `addNewOval(rectangle [, noFill [, noStroke]])` | An oval that fits the rectangle |
| `addNewLine(from, to)` | A line |
| `addNewText(rectangle [, text])` | A text field |
| `addNewPrimitiveRectangle(rectangle, roundness [, noFill [, noStroke]])`, `addNewPrimitiveOval(rectangle [, noFill [, noStroke]])` | Rectangles and ovals whose corners and angles can be changed later |
| `importFile(uri [, toLibrary])` | A picture, sound, movie or drawing from a file, on the stage or only in the library |
| `addItem(point, item)`, `library.addItemToDocument(point, name)` | An instance of [a library item](library.md#changing-it) |

After a rectangle, oval or line nothing is selected; a new text is selected in SplashCraft. Drawing on
a locked or hidden layer is an error.

### Shapes flow together

With `fl.objectDrawingMode` off, all that is drawn on one frame of a layer becomes one shape, as with the
drawing tools. Two rectangles are then *one* element:

```jsfl
var doc = fl.getDocumentDOM();
var frame = doc.getTimeline().layers[0].frames[0];
doc.addNewRectangle({left: 0, top: 0, right: 50, bottom: 50}, 0);
doc.addNewRectangle({left: 100, top: 0, right: 150, bottom: 50}, 0);
fl.trace(frame.elements.length);

fl.objectDrawingMode = true;
doc.addNewRectangle({left: 200, top: 0, right: 250, bottom: 50}, 0);
fl.trace(frame.elements.length);
fl.objectDrawingMode = false;
```

```text?output
1
2
```

To keep things apart, turn it on, group each one, or make symbols of them.

## Selecting

| Member | Is or does |
|---|---|
| `selection` | The selected elements, an array. Assign an array of elements to select these |
| `selectAll()`, `selectNone()` | All on unlocked layers; none |
| `setSelectionRect(rectangle [, replace [, contactSensitive]])` | Selects what is in a rectangle, as dragging with the Selection tool |
| `mouseClick(point, toggle, shift)`, `mouseDblClk(point, alt, shift [, toggle])` | Clicks, which can take one fill or line of a shape |
| `getSelectionRect()` | The box around the selection, or 0 if nothing is selected |

Selecting an element you know is safer than clicking at it:

```jsfl
var doc = fl.getDocumentDOM();
doc.addNewText({left: 10, top: 10, right: 110, bottom: 30}, "one");
doc.addNewText({left: 10, top: 50, right: 110, bottom: 70}, "two");
var elements = doc.getTimeline().layers[0].frames[0].elements;
doc.selection = [elements[0]];
fl.trace(doc.selection.length + " " + doc.selection[0].getTextString());
```

```text?output
1 one
```

## Working on the selection

| Call | Does |
|---|---|
| `moveSelectionBy(distance)` | Moves by `{x, y}` |
| `setSelectionBounds(rectangle [, contactSensitive])` | Moves and sizes so that it fills a rectangle |
| `scaleSelection(x, y [, corner])` | Sizes: 1 stays, 2 is double |
| `rotateSelection(angle [, corner])` | Turns, clockwise |
| `skewSelection(x, y [, edge])` | Slants |
| `transformSelection(a, b, c, d)` | All three, with a matrix |
| `setTransformationPoint(point)`, `getTransformationPoint()` | The point it turns and scales around |
| `resetTransformation()` | Takes scaling and turning away again |
| `arrange(where)` | `"front"`, `"forward"`, `"backward"`, `"back"` |
| `align(how [, toStage])` | `"left"`, `"right"`, `"top"`, `"bottom"`, `"vertical center"`, `"horizontal center"` |
| `distribute(how [, toStage])` | Even distances: `"left edge"`, `"horizontal center"`, `"right edge"`, `"top edge"`, `"vertical center"`, `"bottom edge"` |
| `space(direction [, toStage])` | Even gaps: `"horizontal"` or `"vertical"` |
| `match(width, height [, toStage])` | The same width, the same height: `true` or `false` for each |
| `setAlignToDocument(on)`, `getAlignToDocument()` | Whether these four go by the stage when you leave out `toStage` |
| `moveSelectedBezierPointsBy(distance)` | Moves the points selected with the Subselection tool |
| `duplicateSelection()`, `deleteSelection()` | A copy; deletes |
| `clipCut()`, `clipCopy()`, `clipPaste([inPlace])` | The clipboard |
| `group()`, `unGroup()` | A group of them; undoes it |
| `breakApart()` | Takes apart: a text into letters, an instance or group into what is in it |
| `distributeToLayers()` | Each on a layer of its own |
| `unlockAllElements()` | Unlocks all in the frame |

`corner` is one of `"top left"`, `"top right"`, `"bottom left"`, `"bottom right"` and the middles of the
sides, and says around which point. It is the transformation point if you leave it out.

### Making a symbol

`convertToSymbol(type, name, registration)` makes a symbol of the selection and leaves its instance
selected. `type` is `"movie clip"`, `"button"` or `"graphic"`. With `""` for the name the
program finds one. `registration` says where its zero point is: `"top left"`, `"center"` and so on.
It gives the new library item. A name that is taken is an error.

```jsfl
var doc = fl.getDocumentDOM();
doc.addNewOval({left: 100, top: 100, right: 140, bottom: 140});
doc.selectAll();
var item = doc.convertToSymbol("movie clip", "Ball", "center");
item.linkageExportForAS = true;
item.linkageClassName = "Ball";
fl.trace(item.name + " at " + doc.selection[0].x + ", " + doc.selection[0].y);
```

```text?output
Ball at 120, 120
```

`swapElement(name)` shows another library item in place of the one the selected instance has.

### Drawing objects together

| Call | Does |
|---|---|
| `union()` | One drawing object of all; also makes one of a shape |
| `intersect()` | What all have in common |
| `punch()` | Cuts the topmost out of the others |
| `crop()` | Keeps of the others what is under the topmost |
| `deleteEnvelope()` | Takes away the bending of the Envelope option; `false` if there was none |
