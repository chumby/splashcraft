# Sprites, Clips and Buttons

`Sprite`, `MovieClip` and `SimpleButton` are in `flash.display`. They have all that
[display objects](display.md) have.

## Sprite

A container with a drawing: the class to extend for most things on the screen.

| Member | Is |
|---|---|
| `new Sprite()` | An empty one |
| `graphics:Graphics` | To [draw](graphics.md) in; it lies under the children (read only) |
| `buttonMode:Boolean` | Whether it works as a button: a hand for the mouse, and the Enter and space keys click it |
| `useHandCursor:Boolean` | Whether there is a hand, with `buttonMode`; `true` at first |
| `hitArea:Sprite` | Another sprite whose drawing is where the mouse counts |
| `soundTransform:SoundTransform` | The volume and side of the sounds in it |
| `startDrag(lockCenter:Boolean = false, bounds:Rectangle = null):void` | It follows the mouse: with `true` with its origin, else held where it was taken; within `bounds`, in its container's coordinates |
| `stopDrag():void` | Ends that. Only one sprite can be dragged at a time |
| `dropTarget:DisplayObject` | What lies under it while dragged, or where it was dropped (read only). Often a shape in the clip you want: look at its `parent` |
| `startTouchDrag(touchPointID:int, lockCenter:Boolean = false, bounds:Rectangle = null):void`, `stopTouchDrag(touchPointID:int):void` | The same with a finger (10.1) |

A sprite with text in it that should be a button also needs `mouseChildren = false`, or the text
takes the mouse.

```as3
import flash.display.Sprite;
import flash.events.MouseEvent;

var button:Sprite = new Sprite();
button.graphics.beginFill(0x336699);
button.graphics.drawRoundRect(0, 0, 120, 30, 10);
button.buttonMode = true;
button.mouseChildren = false;
button.addEventListener(MouseEvent.CLICK, function(e:MouseEvent):void { trace("clicked"); });
addChild(button);
button.dispatchEvent(new MouseEvent(MouseEvent.CLICK));
```

```text?output
clicked
```

## MovieClip

A sprite with a timeline. The class is *dynamic*: you can give a clip any property.

| Member | Is |
|---|---|
| `new MovieClip()` | An empty one, with a single frame |
| `play():void`, `stop():void` | Lets the timeline run, or halts it. The clips in it go on |
| `gotoAndPlay(frame:Object, scene:String = null):void`, `gotoAndStop(frame:Object, scene:String = null):void` | Goes to a frame, by number or label, and runs or halts |
| `nextFrame():void`, `prevFrame():void` | One further or back, and halts |
| `nextScene():void`, `prevScene():void` | To the first frame of the next or previous scene |
| `currentFrame:int` | The frame it is at, from 1 (read only) |
| `totalFrames:int` | How many there are (read only) |
| `framesLoaded:int` | How many have arrived (read only) |
| `currentLabel:String` | The label at this frame or the last one before it, or `null` (read only) |
| `currentFrameLabel:String` | The label at exactly this frame, or `null` (read only, 10) |
| `currentLabels:Array` | The `FrameLabel`s of the current scene (read only) |
| `currentScene:Scene`, `scenes:Array` | The scene, and all of them. A clip that isn't the main timeline has one (read only) |
| `enabled:Boolean` | Whether it works as a button; `true` at first |
| `trackAsMenu:Boolean` | As a button: whether it also has the release when the mouse was pressed elsewhere |
| `addFrameScript(...frames):void` | Gives frames their scripts: a number from 0 and a function, any number of times. The compiler uses it for scripts on the timeline; it isn't documented by the player's makers and may be missing in others |

```as3
import flash.display.MovieClip;

var hero:MovieClip = new MovieClip();
hero.lives = 3;
hero.lives--;
trace(hero.lives, hero.totalFrames, hero.currentLabel);
```

```text?output
2 1 null
```

- A clip's frame script runs when the timeline gets to it, not in the midst of the script that
  called `gotoAndStop()`. What lies on the new frame may not be there until then.
- A clip with a class of its own: name the class in the symbol's properties in the library, under
  Linkage.

```as3
import flash.display.MovieClip;
import flash.display.FrameLabel;

function showLabels(clip:MovieClip):void {
  for each (var label:FrameLabel in clip.currentLabels) {
    trace(label.frame, label.name);
  }
}
showLabels(this);
```

## Scene and FrameLabel

| Member | Is |
|---|---|
| `Scene`: `name:String` | Its name (read only) |
| `Scene`: `labels:Array` | Its `FrameLabel`s (read only) |
| `Scene`: `numFrames:int` | How many frames it has (read only) |
| `FrameLabel`: `name:String`, `frame:int` | The label, and the number of its frame in the scene (read only) |

## SimpleButton

What a button symbol becomes. It has no timeline and holds no children; it has a display object for
each state. All four can be the same one.

| Member | Is |
|---|---|
| `new SimpleButton(upState:DisplayObject = null, overState:DisplayObject = null, downState:DisplayObject = null, hitTestState:DisplayObject = null)` | |
| `upState`, `overState`, `downState` | What is seen: at rest, under the mouse, pressed |
| `hitTestState` | Its drawing is where the mouse counts; never seen. Without it the button can't be clicked |
| `enabled:Boolean` | When `false` the button no longer changes its look, but the mouse events still come. To stop those set `mouseEnabled` |
| `useHandCursor:Boolean` | Whether the mouse becomes a hand; `true` at first |
| `trackAsMenu:Boolean` | Whether it also has the release when the mouse was pressed elsewhere |
| `soundTransform:SoundTransform` | For the sounds of its states |

```as3
import flash.display.*;

function face(color:uint):Shape {
  var s:Shape = new Shape();
  s.graphics.beginFill(color);
  s.graphics.drawRect(0, 0, 80, 24);
  return s;
}
var ok:SimpleButton = new SimpleButton(face(0x999999), face(0xBBBBBB), face(0x666666), face(0));
addChild(ok);
trace(ok.width, ok.height, ok.enabled);
```

```text?output
80 24 true
```
