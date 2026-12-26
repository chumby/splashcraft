# Fills, Strokes and Filters

## Fills and strokes

| Call | Does |
|---|---|
| `setFillColor(color)` | A plain fill; `null` for none |
| `setStroke(color, size, style)` | The whole stroke |
| `setStrokeColor(color)`, `setStrokeSize(size)`, `setStrokeStyle(style)` | One part of it |
| `swapStrokeAndFill()` | Changes the two colors about |
| `getCustomFill([where])`, `setCustomFill(fill)` | The fill as an object, also gradients and pictures |
| `getCustomStroke([where])`, `setCustomStroke(stroke)` | The stroke as an object |

All are calls of the document. They change the Tools panel, for what is drawn next, and the selected
shapes. `where` is `"selection"`, which it is if you leave it out, or `"toolbar"`.

```jsfl
var doc = fl.getDocumentDOM();
var fill = doc.getCustomFill("toolbar");
fill.style = "linearGradient";
fill.colorArray = ["#FF0000", "#FFFF00"];
fill.posArray = [0, 255];
doc.setCustomFill(fill);
doc.addNewRectangle({left: 0, top: 0, right: 200, bottom: 50}, 0, false, true);

doc.selectAll();
fill = doc.getCustomFill("selection");
fl.trace(fill.style + " " + fill.colorArray.join());
```

```text?output
linearGradient #ff0000,#ffff00
```

Begin with an object from `getCustomFill()`, as here: in the legacy program one written out with `{}` can
end the whole program.

### A fill

| Property | Is |
|---|---|
| `style` | `"noFill"`, `"solid"`, `"linearGradient"`, `"radialGradient"` or `"bitmap"` |
| `color` | The color, for `"solid"` |
| `colorArray`, `posArray` | The colors of a gradient, and where each is, 0 to 255 |
| `matrix` | How the gradient or picture lies |
| `focalPoint` | How far the middle of a radial gradient is moved, -255 to 255 |
| `overflow` | Beyond the gradient: `"extend"`, `"reflect"` or `"repeat"` |
| `linearRGB` | Whether colors are mixed as light is |
| `bitmapPath`, `bitmapIsClipped` | The picture's name in the library, and whether it isn't repeated |

### A stroke

| Property | Is |
|---|---|
| `style` | `"noStroke"`, `"solid"`, `"dashed"`, `"dotted"`, `"ragged"`, `"stipple"` or `"hatched"` |
| `thickness`, `color` | Its width and color |
| `shapeFill` | Its fill, which can be a gradient |
| `capType`, `joinType`, `miterLimit` | Ends and corners: `"none"`, `"round"`, `"square"`; `"miter"`, `"round"`, `"bevel"` |
| `scaleType` | What gets thicker with the clip: `"normal"`, `"horizontal"`, `"vertical"`, `"none"` |
| `strokeHinting` | Whether lines are put on whole pixels |
| `breakAtCorners` | Whether dashes begin anew at corners |
| `dash1`, `dash2` | `"dashed"`: a dash, a gap |
| `dotSpace` | `"dotted"`: the gap |
| `pattern`, `waveHeight`, `waveLength` | `"ragged"` |
| `dotSize`, `variation`, `density` | `"stipple"` |
| `hatchThickness`, `space`, `jiggle`, `rotate`, `curve`, `length` | `"hatched"` |

## Shapes as a whole

| Call of the document | Does to the selected shapes |
|---|---|
| `convertLinesToFills()` | Makes fills of lines |
| `optimizeCurves(smoothing, repeat)` | Fewer curves; 0 to 100 |
| `smoothSelection()`, `straightenSelection()` | As the options of the Pencil |
| `traceBitmap(threshold, minimumArea, curveFit, cornerThreshold)` | Makes shapes of a picture. `curveFit` is `"pixels"`, `"very tight"`, `"tight"`, `"normal"`, `"smooth"`, `"very smooth"`; the last is `"many corners"`, `"normal"`, `"few corners"` |

SplashCraft adds `expandFill(distance)`, `softenFillEdges(distance, steps)`,
`convertSelectionToBitmap()`, and `advancedSmoothSelection(below, above, strength)` and
`advancedStraightenSelection(strength)`.

## Filters and blending

For the selected text, buttons and movie clips:

| Call of the document | Does |
|---|---|
| `addFilter(name)` | Adds one with its usual values |
| `setFilterProperty(property, index, value)` | Changes one |
| `getFilters()`, `setFilters(filters)` | All, as an array of objects |
| `changeFilterOrder(from, to)` | Moves one |
| `enableFilter(index)`, `disableFilter(index)`, `enableAllFilters()`, `disableAllFilters()`, `disableOtherFilters(index)` | Switches them on and off |
| `removeFilter(index)`, `removeAllFilters()` | Removes them |
| `setBlendMode(mode)`, `getBlendMode()` | `"normal"`, `"layer"`, `"multiply"`, `"screen"`, `"overlay"`, `"hardlight"`, `"lighten"`, `"darken"`, `"difference"`, `"add"`, `"subtract"`, `"invert"`, `"alpha"`, `"erase"` |

```jsfl
var doc = fl.getDocumentDOM();
doc.addNewText({left: 10, top: 10, right: 110, bottom: 30}, "Title");
doc.addFilter("dropShadowFilter");
doc.setFilterProperty("blurX", 0, 8);

var filters = doc.getFilters();
filters[0].distance = 10;
doc.setFilters(filters);
filters = doc.getFilters();
fl.trace(filters.length + " " + filters[0].name + " " + filters[0].blurX + " " + filters[0].distance);
```

```text?output
1 dropShadowFilter 8 10
```

Every filter has `name` and `enabled`. The rest:

| Filter | Properties |
|---|---|
| `"blurFilter"` | `blurX`, `blurY`, `quality` |
| `"glowFilter"` | `blurX`, `blurY`, `color`, `strength`, `quality`, `inner`, `knockout` |
| `"dropShadowFilter"` | As glow, with `angle`, `distance`, `hideObject` |
| `"bevelFilter"` | `blurX`, `blurY`, `strength`, `quality`, `angle`, `distance`, `knockout`, `shadowColor`, `highlightColor`, `type` |
| `"gradientGlowFilter"`, `"gradientBevelFilter"` | `blurX`, `blurY`, `strength`, `quality`, `angle`, `distance`, `knockout`, `type`, and the colors |
| `"adjustColorFilter"` | `brightness`, `contrast`, `saturation`, `hue` |

`quality` is `"low"`, `"medium"` or `"high"`, `type` is `"inner"`, `"outer"` or `"full"`, and `strength` is in percent.
