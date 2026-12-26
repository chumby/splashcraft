# Tools of Your Own

A script in the folder `Tools` of the settings can be a tool. The program calls functions in it, by these
names; those you don't need you leave out:

| Function | When |
|---|---|
| `configureTool()` | When the program starts: say here what the tool is |
| `activate()`, `deactivate()` | The tool was chosen, or another one |
| `mouseDown(point)`, `mouseMove(point)`, `mouseUp(point)`, `mouseDoubleClick(point)` | The mouse |
| `keyDown()`, `keyUp()` | A key |
| `setCursor()` | The pointer is to be set |
| `notifySettingsChanged()` | The options of the tool were changed |

This one draws a triangle in the box you drag:

```jsfl?part
function configureTool() {
    var tool = fl.tools.activeTool;
    tool.setToolName("triangle");
    tool.setIcon("Triangle.png");
    tool.setMenuString("Triangle Tool");
    tool.setToolTip("Triangle Tool");
    tool.setPI("shape");
}

function setCursor() {
    fl.tools.setCursor(0);
}

function mouseDown(point) {
    fl.drawingLayer.beginDraw();
}

function outline() {
    var a = fl.tools.penDownLoc;
    var b = fl.tools.snapPoint(fl.tools.penLoc);
    var path = fl.drawingLayer.newPath();
    path.addPoint((a.x + b.x) / 2, a.y);
    path.addPoint(b.x, b.y);
    path.addPoint(a.x, b.y);
    path.close();
    return path;
}

function mouseMove(point) {
    if (fl.tools.mouseIsDown) {
        fl.drawingLayer.beginFrame();
        fl.drawingLayer.drawPath(outline());
        fl.drawingLayer.endFrame();
    }
}

function mouseUp(point) {
    fl.drawingLayer.endDraw();
    outline().makeShape();
}
```

## The tool

`fl.tools.activeTool` is the tool chosen, and in `configureTool()` the one being set up. `fl.tools.toolObjs`
has all.

| Member | Is or does |
|---|---|
| `setToolName(name)`, `setMenuString(text)`, `setToolTip(text)` | Its names |
| `setIcon(file)`, `iconID` | Its picture, a PNG beside the script; its number |
| `setPI(kind)` | What the Properties panel shows for it: `"shape"`, `"text"` or `"movie"` |
| `showPIControl(control, show)`, `enablePIControl(control, enable)` | Single controls there, such as `"fill"` and `"stroke"` |
| `setOptionsFile(file)` | An XML file with options, for the button *Options...* |
| `showTransformHandles(show)` | The handles of the Free Transform tool |
| `position`, `depth` | Its place in the Tools panel |

An option in the XML file is a property of the tool with the same name.

## Mouse and keys

| Member of `fl.tools` | Is or does |
|---|---|
| `penLoc`, `penDownLoc` | Where the pointer is, and where the button went down |
| `mouseIsDown` | Whether the button is down |
| `shiftIsDown`, `altIsDown`, `ctlIsDown` | Whether these keys are |
| `getKeyDown()` | The number of the key pressed last |
| `snapPoint(point)` | The point as it snaps to the grid and other things |
| `constrainPoint(from, to)` | The point in a straight or diagonal line while Shift is down |
| `setCursor(number)` | The pointer: 0 a plus, 1 a black arrow, 2 a white arrow, 3 four ways, 4 left and right, 5 up and down, 6 an X, 7 a hand |
| `setCreatingBbox()` | Says that the tool drags out a box |

## Drawing while you drag

`fl.drawingLayer` draws lines over the stage that aren't in the document:

| Call | Does |
|---|---|
| `beginDraw([keep])`, `endDraw()` | Begins and ends. `keep` leaves the last picture there |
| `beginFrame()`, `endFrame()` | Around each picture; the one before goes |
| `moveTo(x, y)`, `lineTo(x, y)` | Goes, draws a line |
| `curveTo(x1, y1, x2, y2)`, `cubicCurveTo(x1, y1, x2, y2, x3, y3)` | Curves with one and two control points |
| `drawPath(path)` | Draws a [path](elements.md#a-shape-from-a-script) |
| `setColor(color)` | The color of the lines |
| `setFill()`, `setStroke()` | Accepted for old tools; they do nothing |
| `newPath()` | A new path, for `makeShape()` at the end |
