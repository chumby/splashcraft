# Motion

A frame knows its tween. `tweenType` is `"none"`, `"motion"` for a classic tween, `"shape"`, or
`"motion object"` for the motion tweens that came with version 4 of the Creative Suite, CS4.

## Classic tweens

A classic tween goes from one keyframe to the next, between instances of the same symbol:

```jsfl
var doc = fl.getDocumentDOM();
var timeline = doc.getTimeline();
doc.addNewOval({left: 0, top: 0, right: 40, bottom: 40});
doc.selectAll();
doc.convertToSymbol("graphic", "Ball", "center");

timeline.insertFrames(23);
timeline.insertKeyframe(23);
timeline.layers[0].frames[23].elements[0].x = 400;
timeline.setFrameProperty("tweenType", "motion", 0);
timeline.setFrameProperty("tweenEasing", 100, 0);

var frame = timeline.layers[0].frames[0];
fl.trace(frame.tweenType + " " + frame.tweenEasing + " " + frame.duration);
```

```text?output
motion 100 23
```

| Property of the frame | Is |
|---|---|
| `tweenType` | See above |
| `tweenEasing` | -100 begins slowly, 100 ends slowly |
| `motionTweenRotate`, `motionTweenRotateTimes` | `"none"`, `"auto"`, `"clockwise"` or `"counter-clockwise"`; how often |
| `motionTweenOrientToPath`, `motionTweenSnap` | Whether it turns with its guide, and stays on it |
| `motionTweenScale` | Whether its size changes too |
| `motionTweenSync` | Whether a graphic keeps in step |
| `hasCustomEase` | Whether a curve is used in place of `tweenEasing` |
| `useSingleEaseCurve` | Whether one curve is for all |
| `setCustomEase(property, points)`, `getCustomEase([property])` | The curve: `"all"`, `"position"`, `"rotation"`, `"scale"`, `"color"` or `"filters"` |

The points of a curve go from `{x: 0, y: 0}` to `{x: 1, y: 1}`, with two control points for each
piece: 4 of them, or 7, or 10.

`timeline.createMotionTween([from [, to]])` makes a classic tween, turning what is there into symbols, and
`timeline.addMotionGuide()` adds a guide layer above the current one.

## Shape tweens

They change one shape into another. `shapeTweenBlend` is `"distributive"` or `"angular"`, and
`tweenEasing` works as above.

```jsfl
var doc = fl.getDocumentDOM();
var timeline = doc.getTimeline();
doc.addNewOval({left: 0, top: 0, right: 40, bottom: 40});
timeline.insertFrames(9);
timeline.insertBlankKeyframe(9);
doc.addNewRectangle({left: 200, top: 0, right: 240, bottom: 40}, 0);
timeline.setFrameProperty("tweenType", "shape", 0);
fl.trace(timeline.layers[0].frames[0].tweenType);
```

```text?output
shape
```

SplashCraft can also set shape hints, see [SplashCraft's Additions](additions.md#shape-hints).

## Motion tweens

These belong to one instance, over a span of frames. Changing it at a frame sets a key there:

```jsfl
var doc = fl.getDocumentDOM();
var timeline = doc.getTimeline();
doc.addNewOval({left: 0, top: 0, right: 40, bottom: 40});
doc.selectAll();
doc.convertToSymbol("movie clip", "Ball", "center");
timeline.insertFrames(23);
timeline.setSelectedFrames(0, 1);
timeline.createMotionObject();

timeline.currentFrame = 20;
timeline.layers[0].frames[20].elements[0].x = 300;
fl.trace(timeline.layers[0].frames[0].isMotionObject());
```

```text?output
true
```

| Member of the frame | Is or does |
|---|---|
| `isMotionObject()`, `is3DMotionObject()` | Whether it has such a tween, and one in 3D |
| `hasMotionPath()`, `selectMotionPath(select)` | Whether it moves along a path; selects it |
| `getMotionObjectXML()`, `setMotionObjectXML(xml [, endAtHere])` | The tween, as XML |
| `setMotionObjectDuration(frames [, stretch])` | Makes the span longer or shorter; `stretch` moves its keys too |
| `convertMotionObjectTo2D()`, `convertMotionObjectTo3D()` | Changes the kind |
| `tweenInstanceName` | The name of the instance |

| Call of the timeline | Does |
|---|---|
| `createMotionObject([from [, to]])`, `removeMotionObject([from [, to]])` | Makes and removes the tween |
| `copyMotion()`, `pasteMotion()` | Takes the motion of the selected frames to another instance |
| `copyMotionAsAS3()` | Puts it on the clipboard as ActionScript 3.0 |

### Motion presets

`fl.presetPanel` is the Motion Presets panel. A preset is named by its path: `"Default Presets/fade-in"`.

| Member | Is or does |
|---|---|
| `items` | All, with `name`, `path`, `level`, `isFolder`, `isDefault` and `open` |
| `applyPreset([path])` | Gives a preset to the selected instance |
| `findItemIndex([name])`, `selectItem(path [, replace [, select]])`, `getSelectedItems()` | Finding and selecting |
| `newFolder([path])`, `moveToFolder(folder [, path])`, `renameItem(name)`, `expandFolder([open [, withInner [, path]]])` | Keeping order |
| `deleteItem([path])`, `deleteFolder([path])` | Deletes |
| `importItem(uri [, path])`, `exportItem(uri [, path])` | From and to a file |

## In space

Movie clips can be moved and turned in three dimensions, in movies for ActionScript 3.0:

| Call of the document | Does |
|---|---|
| `rotate3DSelection(angles, global)` | Turns by `{x, y, z}` |
| `translate3DSelection(distance, global)` | Moves by `{x, y, z}` |
| `translate3DCenter(point)` | Moves the point it turns around |
| `setStageVanishingPoint(point)`, `setStageViewAngle(angle)` | The perspective |
| `resetTransformation()` | Back to flat |
