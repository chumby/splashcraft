# The Stage

There is one `flash.display.Stage`. Every display object that is on it has it as `stage`. It holds
the main timeline, and is a container like [others](display.md): what is added to it lies over the
movie.

```as3
import flash.display.*;

stage.scaleMode = StageScaleMode.NO_SCALE;
stage.align = StageAlign.TOP_LEFT;
stage.addEventListener(Event.RESIZE, arrange);
arrange();

function arrange(event:Event = null):void {
  // place things by stage.stageWidth and stage.stageHeight
}
```

## Properties

| Member | Is |
|---|---|
| `stageWidth:int`, `stageHeight:int` | The size. With `NO_SCALE` that of the window the movie has, else that of the document |
| `width:Number`, `height:Number` | The size of what is *on* the stage, as with any object |
| `frameRate:Number` | Frames a second, 0.01 to 1000. Setting it changes the whole movie |
| `scaleMode:String` | How the movie fits its window: a constant of `StageScaleMode` |
| `align:String` | Where it lies in the window: a constant of `StageAlign`, or `""` for the middle |
| `quality:String` | A constant of `StageQuality`. It is given back in capitals (`"HIGH"`) |
| `color:uint` | The background (10.2) |
| `focus:InteractiveObject` | What has the keyboard; `null` for nothing |
| `isFocusInaccessible():Boolean` | Whether `focus` is `null` only for reasons of security |
| `stageFocusRect:Boolean` | Whether a frame shows the focus moved with the Tab key |
| `showDefaultContextMenu:Boolean` | Whether the menu of the right mouse button has the player's items |
| `displayState:String` | Whether it fills the screen: a constant of `StageDisplayState` |
| `allowsFullScreen:Boolean` | Whether the page allows that (read only, 10.2) |
| `fullScreenWidth:uint`, `fullScreenHeight:uint` | The size of the screen (read only) |
| `fullScreenSourceRect:Rectangle` | The part of the stage to enlarge to the whole screen |
| `colorCorrection:String`, `colorCorrectionSupport:String` | Whether colours are fitted to the screen, and whether that is possible (read only): constants of `ColorCorrection` and `ColorCorrectionSupport` (10) |
| `softKeyboardRect:Rectangle` | What the keyboard on a device's screen covers (read only, 10.2) |
| `stageVideos:Vector.<StageVideo>` | Films drawn behind the stage by the device (read only, 10.2) |
| `wmodeGPU:Boolean` | Whether the page asked for drawing by the graphics card (read only, 10.1) |
| `invalidate():void` | Asks for one `Event.RENDER` before the next drawing |

```as3
trace(stage.quality, stage.focus, stage.numChildren, stage.getChildAt(0) == root);
```

```text?output
HIGH null 1 true
```

What a single object has makes no sense for the stage: setting its `x`, `alpha`, `filters` or
`name` and the like is an `IllegalOperationError` (2071).

A movie loaded from another domain may not use most of the stage without leave, down to
`addEventListener()`, `hasEventListener()`, `willTrigger()` and `dispatchEvent()`.

## Filling the screen

```as3
import flash.display.StageDisplayState;
import flash.events.*;

stage.addEventListener(MouseEvent.CLICK, function(e:MouseEvent):void {
  if (stage.displayState == StageDisplayState.NORMAL) {
    stage.displayState = StageDisplayState.FULL_SCREEN;
  } else {
    stage.displayState = StageDisplayState.NORMAL;
  }
});
stage.addEventListener(FullScreenEvent.FULL_SCREEN, function(e:FullScreenEvent):void {
  trace(e.fullScreen);
});
```

- In a browser it is only allowed in answer to a click or key, else it is a `SecurityError` (2152),
  and only if the web page has `allowFullScreen` set to `true`.
- The user can always leave with the Escape key.
- In full screen, text can't be typed: only a few keys such as the arrows, the space bar and Enter
  come through. `StageDisplayState.FULL_SCREEN_INTERACTIVE`, which allows typing, is for desktop
  applications.

## Constants

| Class | Constants |
|---|---|
| `StageScaleMode` | `SHOW_ALL` all of the movie as large as fits; `EXACT_FIT` stretched to the window; `NO_BORDER` the window filled, some cut off; `NO_SCALE` the size stays |
| `StageAlign` | `TOP`, `BOTTOM`, `LEFT`, `RIGHT`, `TOP_LEFT`, `TOP_RIGHT`, `BOTTOM_LEFT`, `BOTTOM_RIGHT` |
| `StageQuality` | `LOW` no smoothing; `MEDIUM`; `HIGH` the usual one; `BEST` pictures always smoothed too |
| `StageDisplayState` | `NORMAL`, `FULL_SCREEN`, `FULL_SCREEN_INTERACTIVE` |
| `ColorCorrection` | `DEFAULT`, `ON`, `OFF` |
| `ColorCorrectionSupport` | `UNSUPPORTED`, `DEFAULT_ON`, `DEFAULT_OFF` |
| `FocusDirection` | `TOP`, `BOTTOM`, `NONE`: from which end the focus came in; for desktop applications (10) |
