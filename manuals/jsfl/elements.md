# Elements

Everything on a frame is an element. `elementType` says what kind: `"shape"`, `"text"` or `"instance"`.
[Text](text.md) has a chapter of its own.

## What all have

| Member | Is or does |
|---|---|
| `elementType` | The kind (read only) |
| `name` | The name of the instance |
| `x`, `y` | Where its zero point is |
| `left`, `top`, `width`, `height` | The box around it. `left` and `top` are read only |
| `scaleX`, `scaleY`, `rotation`, `skewX`, `skewY` | Size, 1 being the whole; angles |
| `matrix` | All of these in one object, `{a, b, c, d, tx, ty}` |
| `transformX`, `transformY`, `transformationPoint`, `getTransformationPoint()`, `setTransformationPoint(point)` | The point it turns and scales around |
| `objectSpaceBounds` | Its box without its own turning and scaling (read only) |
| `depth` | 0 for the frontmost of the layer (read only) |
| `layer` | The layer it is on (read only) |
| `selected`, `locked` | Whether it is |
| `setPersistentData(name, type, value)`, `getPersistentData(name)`, `hasPersistentData(name)`, `removePersistentData(name)` | Values kept in the element, as [in a document](document.md#keeping-data-in-a-document). `doc.addDataToSelection()` and `doc.removeDataFromSelection()` do it for all that is selected |

A matrix or point you get is a copy. Change it, then assign it:

```jsfl
var doc = fl.getDocumentDOM();
doc.addNewText({left: 10, top: 10, right: 110, bottom: 30}, "Hello");
var element = doc.selection[0];

element.matrix.tx = 300;
fl.trace(element.x);

var matrix = element.matrix;
matrix.tx = 300;
element.matrix = matrix;
fl.trace(element.x);
```

```text?output
12
300
```

`doc.setElementProperty(property, value)` sets a property of all selected elements, and
`doc.getElementProperty(property)` reads it: `null` if they differ.

## Instances

| Member | Is |
|---|---|
| `instanceType` | `"symbol"`, `"bitmap"`, `"compiled clip"`, `"embedded video"`, `"linked video"` or `"video"` (read only) |
| `libraryItem` | The item it shows. Assign another to swap it |

An instance of a bitmap also has its size in dots, `hPixels` and `vPixels`, and `getBits()` and `setBits(bits)`: an object with `width`, `height`,
`depth`, `cTab` for the colors of a palette, and `bits`, the bytes.

An instance of a symbol has these:

| Property | Is |
|---|---|
| `symbolType` | `"movie clip"`, `"button"` or `"graphic"`, whatever the item is |
| `actionScript` | The script on it, in ActionScript 2.0 |
| `visible` | Whether it is seen |
| `blendMode` | See [filters and blending](styles.md#filters-and-blending) |
| `filters` | Its filters |
| `cacheAsBitmap`, `bitmapRenderMode` | Drawn as a picture: `"none"`, `"cache"` or `"export"` |
| `backgroundColor`, `usesBackgroundColor` | A color behind it. The legacy program calls the second `useBackgroundColor` |
| `buttonTracking` | For buttons: `"button"` or `"menu"` |
| `firstFrame`, `loop` | For graphics: the frame it begins with, and `"loop"`, `"play once"` or `"single frame"` |
| `accName`, `description`, `shortcut`, `tabIndex`, `silent`, `forceSimple` | For screen readers |

### Color

| Member | Is or does |
|---|---|
| `colorMode` | `"none"`, `"brightness"`, `"tint"`, `"alpha"` or `"advanced"` |
| `brightness` | -100 to 100, in the mode `"brightness"` |
| `tintColor`, `tintPercent` | A color and how much of it |
| `colorAlphaPercent` | How opaque, 0 to 100 |
| `colorRedPercent`, `colorGreenPercent`, `colorBluePercent` | How much stays of each color |
| `colorRedAmount`, `colorGreenAmount`, `colorBlueAmount`, `colorAlphaAmount` | What is added, -255 to 255 |

The document sets it for all selected instances: `setInstanceAlpha(percent)`,
`setInstanceBrightness(percent)` and `setInstanceTint(color, percent)`.

```jsfl
var doc = fl.getDocumentDOM();
doc.addNewOval({left: 0, top: 0, right: 50, bottom: 50});
doc.selectAll();
doc.convertToSymbol("movie clip", "Dot", "center");
doc.setInstanceAlpha(40);
var dot = doc.selection[0];
dot.name = "dot_mc";
fl.trace(dot.name + " " + dot.colorMode + " " + dot.colorAlphaPercent);
```

```text?output
dot_mc alpha 40
```

### Components

An instance of a component has `parameters`, an array of objects:

| Member | Is or does |
|---|---|
| `name`, `value` | The parameter; `value` can be set |
| `valueType`, `category`, `verbose` | `"String"`, `"Boolean"`, `"List"`...; its group; whether the Properties panel shows it too |
| `listIndex` | Which entry of a list is chosen |
| `insertItem(index, name, value, type)`, `removeItem(index)` | Changes a list |

`fl.componentsPanel.addItemToDocument(point, category, name)` puts a component from the Components panel
on the stage, and `fl.componentsPanel.reload()` reads its folder anew.

## Shapes

| Member | Is |
|---|---|
| `isDrawingObject`, `isGroup` | Whether it is a drawing object, or a group; both read only |
| `members` | What is in a group |
| `isRectangleObject`, `isOvalObject` | Whether it is one of the primitives |
| `vertices`, `edges`, `contours` | Its points, its lines and curves, its areas |
| `beginEdit()`, `endEdit()` | Put around many changes, so that the shape is worked out only once |
| `deleteEdge(index)` | Deletes a line |
| `numCubicSegments`, `getCubicSegmentPoints(index)` | The curves as four points each, as other drawing programs have them |

A group is a shape as well: ask `isGroup` first.

```jsfl
var doc = fl.getDocumentDOM();
doc.addNewRectangle({left: 0, top: 0, right: 100, bottom: 50}, 0);
var shape = doc.getTimeline().layers[0].frames[0].elements[0];
fl.trace(shape.edges.length + " edges, " + shape.vertices.length + " points");

shape.beginEdit();
for (var i = 0; i < shape.vertices.length; i++) {
    var point = shape.vertices[i];
    if (point.x == 100 && point.y == 0) {
        point.setLocation(150, 0);
    }
}
shape.endEdit();
fl.trace(shape.width);
```

```text?output
4 edges, 4 points
150
```

### Edges, points and areas

An **edge** is a straight line or a curve with one control point:

| Member | Is or does |
|---|---|
| `isLine` | Whether it is straight |
| `getControl(index)`, `setControl(index, x, y)` | 0 its beginning, 1 the control point, 2 its end |
| `splitEdge(where)` | Two of it, 0 to 1 |
| `stroke` | Its [stroke](styles.md#a-stroke) |
| `getHalfEdge(index)` | One of its two directions, 0 or 1 |
| `id`, `cubicSegmentIndex` | A number of its own; the curve it belongs to |

A **vertex** has `x`, `y`, `setLocation(x, y)` and `getHalfEdge()`.

A **contour** goes around an area: `interior` says whether something is inside, `fill` is its
[fill](styles.md#a-fill), `orientation` the direction round it, and `getHalfEdge()` where to begin.

A **half edge** is an edge in one direction, with the area on its side. From one you walk on:

| Member | Gives |
|---|---|
| `getNext()`, `getPrev()` | The next and the previous round the area |
| `getOppositeHalfEdge()` | The other direction |
| `getVertex()`, `getEdge()` | Where it begins; its edge |
| `id`, `index` | A number; 0 or 1 |

### Primitives

| Property | Of | Is |
|---|---|---|
| `topLeftRadius`, `topRightRadius`, `bottomLeftRadius`, `bottomRightRadius` | Rectangles | How round each corner is |
| `lockFlag` | Rectangles | Whether all corners are alike |
| `startAngle`, `endAngle` | Ovals | Where a slice begins and ends |
| `innerRadius` | Ovals | The hole, in percent |
| `closePath` | Ovals | Whether a slice is closed and filled |

They are read only. To set them, select the element and use `doc.setRectangleObjectProperty(property, value)`
or `doc.setOvalObjectProperty(property, value)`. `doc.resetRectangleObject()` and `doc.resetOvalObject()` put
all back.

### A shape from a script

`fl.drawingLayer.newPath()` gives a path, on which a script can build any shape:

```jsfl
var path = fl.drawingLayer.newPath();
path.addPoint(0, 0);
path.addPoint(100, 0);
path.addPoint(50, 80);
path.close();
path.makeShape();

fl.getDocumentDOM().selectAll();
var shape = fl.getDocumentDOM().selection[0];
fl.trace(shape.vertices.length + " " + shape.contours.length);
```

```text?output
3 2
```

| Member | Does |
|---|---|
| `addPoint(x, y)` | A line to there, or the first point |
| `addCurve(x1, y1, x2, y2, x3, y3)` | A curve with one control point: beginning, control point, end |
| `addCubicCurve(x1, y1, x2, y2, x3, y3, x4, y4)` | A curve with two |
| `newContour()` | Begins a piece of its own, such as a hole |
| `close()`, `clear()` | Goes back to the first point; empties the path |
| `nPts` | How many points it has |
| `makeShape([noFill [, noStroke]])` | Puts it on the stage |
