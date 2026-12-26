# Display Objects

All that is seen in a movie is a *display object*, and lies in a tree: the stage holds the main
timeline, that holds clips, shapes and text fields, the clips hold others. An object is drawn if it
is in the tree; making it is not enough.

```as3
import flash.display.Sprite;

var box:Sprite = new Sprite();
box.graphics.beginFill(0xCC0000);
box.graphics.drawRect(0, 0, 100, 50);
box.x = 20;
box.y = 30;
trace(box.stage, box.parent);
addChild(box);
trace(box.stage == stage, box.parent == this, box.width, box.height);
```

```text?output
null null
true true 100 50
```

## The classes

| Class | Is |
|---|---|
| `DisplayObject` | What they all have: place, size, turn, filters. You can't make one |
| `Shape` | A drawing made by script. The lightest; has only `graphics`, and no mouse events |
| `Bitmap` | A picture: see [Bitmaps](bitmaps.md) |
| `MorphShape` | A shape tween on the timeline. Only the timeline makes them |
| `AVM1Movie` | A loaded movie in ActionScript 1.0 or 2.0: see [Loading Movies and Pictures](loader.md) |
| `Video` | A film |
| `StaticText` | Text from the timeline that isn't dynamic |
| `InteractiveObject` | What can have the mouse and the focus. You can't make one |
| `SimpleButton` | A button: see [Sprites, Clips and Buttons](movieclip.md) |
| `TextField` | Text |
| `DisplayObjectContainer` | What can hold others. You can't make one |
| `Sprite` | A container with a drawing |
| `MovieClip` | A sprite with a timeline |
| `Loader` | A container for a loaded movie or picture |
| `Stage` | The top of the tree: see [The Stage](stage.md) |

All of these are in `flash.display`, but for `Video` (`flash.media`), `StaticText` and `TextField`
(`flash.text`).

## DisplayObject

It extends `EventDispatcher`, so all display objects send [events](events.md).

### Place and size

| Member | Is |
|---|---|
| `x:Number`, `y:Number` | Where its origin is in its container, in pixels |
| `width:Number`, `height:Number` | The size of what is in it, as seen. Setting them changes the scale; an empty object stays empty |
| `scaleX:Number`, `scaleY:Number` | 1 is the original size; below 0 it is mirrored |
| `rotation:Number` | Degrees, clockwise; always given from -180 to 180 |
| `z:Number`, `rotationX:Number`, `rotationY:Number`, `rotationZ:Number`, `scaleZ:Number` | In space: see [3D](geom3d.md) (10) |
| `transform:Transform` | The matrix and colour behind these: see [Geometry](geometry.md) |
| `scale9Grid:Rectangle` | The middle part that is stretched while the corners keep their size; `null` for none |
| `scrollRect:Rectangle` | Shows only this part, moved to the origin; `null` for all |
| `mouseX:Number`, `mouseY:Number` | Where the mouse is, in this object's coordinates (read only) |

### Look

| Member | Is |
|---|---|
| `alpha:Number` | 0 is clear, 1 solid. An object with 0 still has the mouse |
| `visible:Boolean` | A hidden object has no mouse events either |
| `blendMode:String` | How it is mixed with what lies behind: a constant of `BlendMode` |
| `blendShader:Shader` | The same by a program; can only be set (10) |
| `filters:Array` | Shadows, glows and so on. The array you get is a copy: change it, then set it again |
| `mask:DisplayObject` | Shows only what is under this object's drawing; `null` for all |
| `cacheAsBitmap:Boolean` | Keeps it as a picture, which is quicker while only its place changes. Always `true` with filters |
| `opaqueBackground:Object` | A solid colour behind it, as a number; `null` for none |

### In the tree

| Member | Is |
|---|---|
| `name:String` | The instance name; the player makes one up (`"instance5"`). That of objects from the timeline can't be set |
| `parent:DisplayObjectContainer` | What it is in, or `null` (read only) |
| `root:DisplayObject` | The main timeline of its movie, or `null` when not on the stage (read only) |
| `stage:Stage` | The stage, or `null` when not on it (read only) |
| `loaderInfo:LoaderInfo` | About the file it came from (read only) |
| `accessibilityProperties:AccessibilityProperties` | For screen readers |

`stage` is `null` in the constructor of an object that isn't on the stage yet. Wait for
`Event.ADDED_TO_STAGE`:

```as3?file=Panel.as
package {
  import flash.display.Sprite;
  import flash.events.Event;

  public class Panel extends Sprite {
    public function Panel() {
      if (stage) begin();
      else addEventListener(Event.ADDED_TO_STAGE, begin);
    }
    private function begin(event:Event = null):void {
      removeEventListener(Event.ADDED_TO_STAGE, begin);
      trace("on the stage", stage != null);
    }
  }
}
```

```as3
var panel:Panel = new Panel();
trace("made");
addChild(panel);
```

```text?output
made
on the stage true
```

### Coordinates and hits

| Member | Is |
|---|---|
| `localToGlobal(point:Point):Point` | A place in this object, on the stage |
| `globalToLocal(point:Point):Point` | The other way round |
| `local3DToGlobal(point3d:Vector3D):Point`, `globalToLocal3D(point:Point):Vector3D` | The same for objects in space (10) |
| `getBounds(targetCoordinateSpace:DisplayObject):Rectangle` | The rectangle around it, in that object's coordinates |
| `getRect(targetCoordinateSpace:DisplayObject):Rectangle` | The same without the thickness of lines |
| `hitTestObject(obj:DisplayObject):Boolean` | Whether the two *rectangles* around them meet |
| `hitTestPoint(x:Number, y:Number, shapeFlag:Boolean = false):Boolean` | Whether a point *of the stage* is in the rectangle, or with `true` on the drawing itself |

```as3
import flash.display.*;
import flash.geom.*;

var disc:Sprite = new Sprite();
disc.graphics.beginFill(0);
disc.graphics.drawCircle(50, 50, 50);
disc.x = 100;
disc.scaleX = 2;
addChild(disc);

trace(disc.localToGlobal(new Point(10, 10)));
trace(disc.globalToLocal(new Point(120, 10)));
trace(disc.getBounds(this));
trace(disc.hitTestPoint(101, 1), disc.hitTestPoint(101, 1, true), disc.hitTestPoint(200, 50, true));
```

```text?output
(x=120, y=10)
(x=10, y=10)
(x=100, y=0, w=200, h=100)
true false true
```

## InteractiveObject

| Member | Is |
|---|---|
| `mouseEnabled:Boolean` | Whether it has mouse events; if not, what lies behind it has them |
| `doubleClickEnabled:Boolean` | Whether it has `DOUBLE_CLICK`; `false` at first |
| `contextMenu:ContextMenu` | Its own menu for the right mouse button |
| `tabEnabled:Boolean` | Whether the Tab key comes to it. At first only for text input and buttons |
| `tabIndex:int` | Its turn; -1 at first, for the order in which they lie |
| `focusRect:Object` | Whether a frame shows the focus: `true`, `false`, or `null` for what the stage says |
| `accessibilityImplementation:AccessibilityImplementation` | For screen readers |
| `needsSoftKeyboard:Boolean`, `softKeyboardInputAreaOfInterest:Rectangle`, `requestSoftKeyboard():Boolean` | The keyboard on the screen of a device: whether the object wants it, what must stay in sight, and to open it (10.2) |

## DisplayObjectContainer

The objects in it, its *children*, are numbered from 0. A higher number is drawn over a lower one,
and there are no gaps: taking one out moves down those above.

| Member | Is |
|---|---|
| `numChildren:int` | How many there are (read only) |
| `addChild(child:DisplayObject):DisplayObject` | Puts it on top. If it is in another container it leaves that |
| `addChildAt(child:DisplayObject, index:int):DisplayObject` | Puts it at a number; those from there on move up |
| `removeChild(child:DisplayObject):DisplayObject`, `removeChildAt(index:int):DisplayObject` | Takes it out; it still exists while a variable has it |
| `getChildAt(index:int):DisplayObject` | The child with this number |
| `getChildByName(name:String):DisplayObject` | With this name, or `null` |
| `getChildIndex(child:DisplayObject):int` | Its number |
| `setChildIndex(child:DisplayObject, index:int):void` | Moves it |
| `swapChildren(child1:DisplayObject, child2:DisplayObject):void`, `swapChildrenAt(index1:int, index2:int):void` | Change places |
| `contains(child:DisplayObject):Boolean` | Whether it is in this container, at any depth; `true` for the container itself |
| `getObjectsUnderPoint(point:Point):Array` | Everything drawn at a point of the stage, the lowest first |
| `areInaccessibleObjectsUnderPoint(point:Point):Boolean` | Whether some were left out for reasons of security |
| `mouseChildren:Boolean` | Whether the children have mouse events; if not, the container is the target for them |
| `tabChildren:Boolean` | Whether the Tab key comes to them |
| `textSnapshot:TextSnapshot` | The static text in it (read only) |

A number that isn't there is a `RangeError` (2006), a child that isn't in the container an
`ArgumentError` (2025).

```as3
import flash.display.*;

var hand:Sprite = new Sprite();
for each (var card:String in ["ace", "king", "queen"]) {
  var one:Sprite = new Sprite();
  one.name = card;
  hand.addChild(one);
}
function list():String {
  var all:Array = [];
  for (var i:int = 0; i < hand.numChildren; i++) all.push(hand.getChildAt(i).name);
  return all.join(" ");
}
trace(list());
hand.setChildIndex(hand.getChildByName("ace"), hand.numChildren - 1);
trace(list());
hand.removeChildAt(0);
trace(list());
while (hand.numChildren > 0) hand.removeChildAt(0);
trace(hand.numChildren);
```

```text?output
ace king queen
king queen ace
queen ace
0
```

- To bring an object to the front, add it again with `addChild()`.
- Objects the timeline placed can be moved and taken out by a script, but the timeline then no longer
  minds them.
- There are no levels and no depths as in ActionScript 2.0, and nothing is made by attaching: use
  `new` with the class given to the library symbol, then `addChild()`.

## Shape

`new Shape()`, with `graphics:Graphics` to [draw](graphics.md) in (read only). A shape is never a
mouse target; the container it lies in is.

## BlendMode

| Constant | Is |
|---|---|
| `BlendMode.NORMAL` | It covers what is behind |
| `BlendMode.LAYER` | The same, but made whole first, so `alpha` works on it as one |
| `BlendMode.MULTIPLY`, `BlendMode.DARKEN` | Multiplied; the darker of each colour part |
| `BlendMode.SCREEN`, `BlendMode.LIGHTEN` | The opposite of multiplying; the lighter |
| `BlendMode.ADD`, `BlendMode.SUBTRACT`, `BlendMode.DIFFERENCE` | Added, taken away, the difference |
| `BlendMode.OVERLAY`, `BlendMode.HARDLIGHT` | Multiplied or screened, by how light the background or the object is |
| `BlendMode.INVERT` | Turns the background's colours round |
| `BlendMode.ALPHA`, `BlendMode.ERASE` | Its alpha is given to, or taken from, the container's picture. The container needs `BlendMode.LAYER` |
| `BlendMode.SHADER` | What `blendMode` says when `blendShader` is set (10) |
