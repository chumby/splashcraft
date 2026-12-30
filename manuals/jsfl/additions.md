# SplashCraft's Additions

These calls are only in SplashCraft. For a script that should also run in the legacy program, ask first
whether they are there:

```jsfl
if (fl.getSWFContents) {
    fl.trace("SplashCraft");
}
```

```text?output
SplashCraft
```

Smaller additions are in the other chapters where they belong.

## Movies and their code

Files are given by URI.

| Call | Does |
|---|---|
| `fl.getSWFContents(uri)` | What is in a movie: `version`, `width`, `height`, `frameRate`, `frameCount`, `actionScript`, `backgroundColor`, `scripts` and `items` |
| `fl.exportSWFContents(uri, folder [, options])` | Writes its pictures, sounds, shapes and scripts into a folder. `options` can have `only`, `frames`, `scale`, `transparent` and `scripts` |
| `fl.decompileSWF(uri)` | ActionScript from its bytecode |
| `fl.disassembleSWF(uri [, {pool, stripDebug}])` | Its bytecode as assembly |
| `fl.convertWASM(uri [, className, swcURI])` | A WebAssembly module (C, C++, Rust…) as an ActionScript 3.0 class in a SWC, beside the module by default. Gives an object with `className`, `swcURI`, `functions`, `imports` (functions the module has to be given), `wasi` (whether it uses the system interface) and `example`, code to start from |
| `doc.importWASM(uri [, className, swcURI])` | The same, the SWC beside the document and added to its library path (`libraryPath` in the object) |
| `fl.assemble(text [, {kind, baseURI, saveURI, includeURI}])` | A movie from assembly, written to `saveURI` or given as bytes |

```jsfl
var doc = fl.getDocumentDOM();
doc.asVersion = 2;
doc.getTimeline().layers[0].frames[0].actionScript = "stop();";
doc.exportSWF("file:///work/a.swf", true);

var movie = fl.getSWFContents("file:///work/a.swf");
fl.trace(movie.width + " x " + movie.height + ", ActionScript " + movie.actionScript);
fl.trace(fl.decompileSWF("file:///work/a.swf").indexOf("stop();") >= 0);
```

```text?output
550 x 400, ActionScript 2
true
```

## Find and replace

`doc.findAndReplace(what)` works as the panel does. `what` has `for`, the kind of thing, `find`, `replace`,
and `wholeWord`, `matchCase` and `regex`.

```jsfl
var doc = fl.getDocumentDOM();
doc.addNewText({left: 10, top: 10, right: 210, bottom: 30}, "Version 1");
doc.findAndReplace({"for": "text", find: "1", replace: "2"});
fl.trace(doc.getTimeline().layers[0].frames[0].elements[0].getTextString());
```

```text?output
Version 2
```

## The document and the view

| Member of the document | Is or does |
|---|---|
| `getViewSettings()`, `setViewSettings(settings)` | Grid, guides and snapping |
| `rulerUnits` | `"pixels"` and other units |
| `autoSave`, `autoSaveMinutes` | Saving by itself |
| `viewAngle3D`, `vanishingPoint3D` | The perspective |
| `addComponent(...)`, `applyPreset(...)` | What the Components and Motion Presets panels do |

`fl.saveAsTemplate(document, name, category, description)` saves a template.

Instances of movie clips have `rotationX`, `rotationY`, `rotationZ`, `z`, `centerPoint3DX`, `centerPoint3DY`
and `centerPoint3DZ`.

## Motion tweens

Calls of the timeline. A `group` is `"position"`, `"scale"`, `"skew"`, `"rotation"`, `"color"`, `"filter"` or
`"all"`.

| Call | Does |
|---|---|
| `insertPropertyKeyframe(group, frame)`, `clearPropertyKeyframe(group, frame)` | Keys |
| `getViewKeyframes(frame)`, `setViewKeyframes(groups, frame)` | Which keys the timeline shows |
| `splitMotion(frame)`, `joinMotion(from, to)` | Two spans of one, one of two |
| `reverseKeyframes(frame)`, `reverseMotionPath(frame)` | Backwards |
| `convertToFrameByFrame(frame)` | A keyframe for each frame |
| `copyMotionProperties(frame)`, `pasteMotionProperties(frame, groups)` | How the object is at one frame |
| `synchronizeSymbols(from, to)` | Graphics in step |

`pasteMotion()` takes an object that says what to paste: `x`, `y`, `scaleX`, `scaleY`, `rotation`, `color`,
`filters`, `blend`, `overrideScale` and `overrideRotation`.

## Shape hints

Calls of the timeline, for the frame a shape tween begins on:

| Call | Does |
|---|---|
| `addShapeHint(frame)` | Adds one and gives its letter |
| `getShapeHints(frame)` | All: `name`, `start` and `end` |
| `setShapeHint(name, start, end, frame)` | Puts one on two points |
| `removeShapeHint(name, frame)`, `removeAllShapeHints(frame)` | Removes them |

## Bones

| Call | Does |
|---|---|
| `doc.addBone(head, tail [, from, to])` | A bone between two instances |
| `doc.addShapeBone(shape, from, to [, joint])` | One in a shape |

The rest are calls of the timeline:

| Call | Does |
|---|---|
| `getArmature(frame)`, `setArmatureProperties(properties, frame)`, `removeArmature()` | All bones of a layer |
| `setBoneProperties(node, properties, frame)` | One bone: `name`, `speed`, `pinned`, `rotation`, `x`, `y`, `springStrength`, `springDamping` |
| `insertPose()`, `clearPose()`, `copyPose()`, `cutPose()`, `pastePose()` | Poses, as keyframes are for others |
| `poseBone(node, point, frame)` | Pulls a bone to a point |
| `getShapeBindings(frame)`, `bindShape(how, points, node, frame)` | Which points go with which bone; `how` is `"add"`, `"toggle"` or `"only"` |

## Behaviors and strings

| Call | Does |
|---|---|
| `fl.getBehaviorDefinitions()` | The behaviors there are |
| `doc.getBehaviors()` | Those of the selected object or frame |
| `doc.addBehavior(name, values, event)`, `doc.editBehavior(index, values)`, `doc.setBehaviorEvent(index, event)` | Adds and changes them |
| `doc.moveBehavior(index, down)`, `doc.removeBehavior(index)` | Moves and removes |
| `doc.getStringsSettings()`, `doc.setStringsSettings(settings)` | The Strings panel: `languages`, `defaultLanguage`, `replace` and `url` |
| `doc.getStrings()`, `doc.setString(id, language, text)`, `doc.removeString(id)` | Its table |
| `doc.setStageLanguage(language)` | The language on the stage |

## Drawing tools

| Call | Does |
|---|---|
| `doc.decoPaint(points, settings)`, `doc.sprayPaint(points, settings)` | Draws with the Deco tool and the Spray Brush |
| `doc.getDecoSettings()`, `doc.setDecoSettings(settings)` | Their options |

`fl.tools` has the options of other tools: `activeToolName`, `brushSize`, `brushShape`, `eraserSize`,
`eraserShape`, `eraserMode`, `lockFill`, `gapSize`, `lassoPolygonMode`, `primitiveOptions`, `shapeOptions` and
`polystarOptions`.
