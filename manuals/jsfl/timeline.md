# Timelines

`doc.getTimeline()` is the timeline shown; `doc.timelines[i]` is a scene's, and `item.timeline` a
symbol's. A timeline has `layers`, a layer has `frames`, and a frame has `elements`:

```jsfl
var timeline = fl.getDocumentDOM().getTimeline();
timeline.setLayerProperty("name", "actions");
timeline.insertFrames(9);
timeline.insertBlankKeyframe(5);
timeline.layers[0].frames[0].name = "start";
timeline.layers[0].frames[5].actionScript = "stop();";

var frames = timeline.layers[0].frames;
for (var i = 0; i < frames.length; i += frames[i].duration) {
    fl.trace(i + ": " + frames[i].duration + " " + frames[i].name + frames[i].actionScript);
}
```

```text?output
0: 5 start
5: 5 stop();
```

As that loop shows, `frames` has an entry for *every* frame, and all frames of one span give the same
object. To meet each keyframe once, go on by `duration`, or compare `startFrame` with the place.

## The timeline

| Property | Is |
|---|---|
| `name` | The scene's or symbol's name |
| `layers`, `layerCount` | The layers, from the top; how many (read only) |
| `frameCount` | The frames of the longest layer (read only) |
| `libraryItem` | The symbol it belongs to; `null` for a scene (read only) |
| `currentFrame`, `currentLayer` | Where the playhead is and which layer is current |

## Layers

| Call | Does |
|---|---|
| `addNewLayer([name [, type [, above]]])` | Adds one and gives its place. `type` is `"normal"`, `"guide"`, `"guided"`, `"mask"`, `"masked"` or `"folder"`; with `above` as `false` it goes below the current one |
| `deleteLayer([index])` | Deletes one, or the current one |
| `reorderLayer(index, other [, before])` | Moves one above another, or with `before` as `false` below it |
| `findLayerIndex(name)` | The places of all layers of that name, an array; `undefined` if there is none |
| `setSelectedLayers(index [, replace])`, `getSelectedLayers()` | Which are selected |
| `setLayerProperty(property, value [, which])`, `getLayerProperty(property)` | A property of the selected layers, or with `which` of `"all"` or the `"others"` |
| `showLayerMasking([index])` | Locks a mask with its layers, so that the stage shows it |

A layer has these properties:

| Property | Is |
|---|---|
| `name` | Its name |
| `layerType` | As for `addNewLayer()` |
| `visible`, `locked`, `outline` | The three marks beside the name |
| `color` | The color of outlines and boxes |
| `height` | 100, 200 or 300 percent |
| `parentLayer` | The folder, mask or guide it is in, or `null`. Assign one to put it there |
| `frames`, `frameCount` | Its frames; how many (read only) |

```jsfl
var timeline = fl.getDocumentDOM().getTimeline();
var folder = timeline.addNewLayer("sounds", "folder");
var layer = timeline.layers[timeline.findLayerIndex("Layer 1")[0]];
layer.parentLayer = timeline.layers[folder];
fl.trace(layer.name + " is in " + layer.parentLayer.name);
```

```text?output
Layer 1 is in sounds
```

## Frames and keyframes

Where a call takes frames, `from` is the first and `to` the one *after* the last. Without them the
call is about the selected frames, or the current one.

| Call | Does |
|---|---|
| `insertFrames([count [, allLayers [, frame]]])` | Makes the layers longer |
| `removeFrames([from [, to]])` | Makes them shorter |
| `insertKeyframe([frame])`, `insertBlankKeyframe([frame])` | A keyframe with the same contents; an empty one |
| `convertToKeyframes([from [, to]])`, `convertToBlankKeyframes([from [, to]])` | The same for each of several frames |
| `clearKeyframes([from [, to]])` | Makes ordinary frames of keyframes |
| `clearFrames([from [, to]])` | Empties frames |
| `cutFrames([from [, to]])`, `copyFrames([from [, to]])`, `pasteFrames([from [, to]])` | The clipboard for frames |
| `reverseFrames([from [, to]])` | Turns the order round |
| `selectAllFrames()` | Selects all |
| `setSelectedFrames(from, to [, replace])` | Selects in the current layers |
| `setSelectedFrames(list [, replace])`, `getSelectedFrames()` | A list with three numbers for each piece: layer, `from`, `to` |
| `setFrameProperty(property, value [, from [, to]])`, `getFrameProperty(property [, from [, to]])` | A property of the frames |
| `startPlayback()`, `stopPlayback()` | Plays the timeline on the stage |
| `copyLayers([from [, to]])`, `cutLayers([from [, to]])`, `pasteLayers([index])`, `duplicateLayers([from [, to]])` | Whole layers. Here `to` is the last one itself |
| `expandFolder(open [, withInner [, index]])` | Opens or closes a layer folder |
| `getGuidelines()`, `setGuidelines(xml)` | The guides pulled from the rulers, as XML |

New documents have one frame, so `insertFrames(9)` makes ten.

A frame has these properties; those about tweens are in [Motion](motion.md):

| Property | Is |
|---|---|
| `elements` | What is on it, from the back: an array |
| `startFrame`, `duration` | Where its span begins, and how many frames it has (read only) |
| `name`, `labelType` | The label, and whether it is a `"name"`, a `"comment"` or an `"anchor"` |
| `actionScript` | The script on it |
| `soundLibraryItem`, `soundName` | The sound, an item of the library; its name |
| `soundSync` | `"event"`, `"start"`, `"stop"` or `"stream"` |
| `soundLoopMode`, `soundLoop` | `"repeat"` or `"loop"`; how often |
| `soundEffect` | `"none"`, `"left channel"`, `"right channel"`, `"fade left to right"`, `"fade right to left"`, `"fade in"`, `"fade out"` or `"custom"` |

## Through a whole document

This function meets every element of all scenes and symbols, which is what most tools begin with:

```jsfl
function visit(timeline, f) {
    for (var l = 0; l < timeline.layers.length; l++) {
        var frames = timeline.layers[l].frames;
        for (var i = 0; i < frames.length; i += frames[i].duration) {
            for (var e = 0; e < frames[i].elements.length; e++) {
                f(frames[i].elements[e], timeline);
            }
        }
    }
}

var doc = fl.getDocumentDOM();
doc.addNewText({left: 10, top: 10, right: 110, bottom: 30}, "Hello");
doc.convertToSymbol("movie clip", "Greeting", "top left");

function show(element, timeline) {
    fl.trace(timeline.name + ": " + element.elementType);
}
for (var i = 0; i < doc.timelines.length; i++) {
    visit(doc.timelines[i], show);
}
for (i = 0; i < doc.library.items.length; i++) {
    if (doc.library.items[i].timeline) {
        visit(doc.library.items[i].timeline, show);
    }
}
```

```text?output
Scene 1: instance
Greeting: text
```
