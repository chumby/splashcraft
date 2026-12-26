# Scripts and movies

A movie's code is a set of classes. Even a script written on a frame ends up in one: the compiler
makes a class for each timeline with code and turns its frame scripts into methods. Knowing that
explains most of what is allowed in a frame script and what isn't.

## Where code goes

| Place | What it holds | When it runs |
|---|---|---|
| A keyframe | Statements, variables, functions | Each time the playhead enters the frame |
| A class file (`.as`) | A class, an interface, a function, a variable or a namespace | When something uses it |
| The document class | The class of the main timeline | When the movie starts |
| A symbol's class | The class of every instance of the symbol | When an instance is made |
| An included file | Any statements | As though they stood where `include` is |

Nothing can be written on a button or movie clip instance. Code that reacts to an instance is a
[listener](events.md) added by a frame script or a class.

## Frame scripts

A frame script is a method of its timeline, so `this` is that timeline. Variables and functions
declared in it are members of the timeline's class.

```as3
var score:int = 10;
trace(this.score);
trace(this is MovieClip);
```

```text?output
10
true
```

This has consequences:

- A variable declared on any frame of a timeline exists from the start, with its type's default
  value. It gets the value in its declaration when the frame's script runs, and again every time
  the playhead comes back.
- A function declared on any frame can be called at any time, even before the playhead has been
  there.
- One name can't be declared twice on a timeline, not even on two frames or layers.
- The names a movie clip has already are taken: `x`, `y`, `name`, `width`, `parent`, `stage`,
  `root` and so on. Such a variable gives this error:

```as3?error
var name:String = "Ann";
```

```text?output
1152: A conflict exists with inherited definition flash.display:DisplayObject.name in namespace public.
```

- Classes, packages, and members marked `private`, `public` or `static` belong in class files.

In a frame script the player's classes can be used without an `import`. Your own classes need one
unless they are in the top-level package.

## The document class

Publish Settings (or the document's Properties) can name a class for the main timeline. It has to
extend `flash.display.Sprite`, or `flash.display.MovieClip` if the main timeline has more than one
frame or has scripts. The player makes one object of it, puts it on the stage and runs its
constructor:

```as3?file=Main.as
package {
  import flash.display.Sprite;

  public class Main extends Sprite {
    public function Main() {
      trace("started");
      trace(stage != null);
    }
  }
}
```

```text?output
started
true
```

If the movie may also be loaded by another one, `stage` is `null` in the constructor there. Wait
for it:

```as3?file=Loaded.as
package {
  import flash.display.Sprite;
  import flash.events.Event;

  public class Loaded extends Sprite {
    public function Loaded() {
      if (stage) init();
      else addEventListener(Event.ADDED_TO_STAGE, init);
    }

    private function init(e:Event = null):void {
      removeEventListener(Event.ADDED_TO_STAGE, init);
      trace("ready");
    }
  }
}
```

```text?output
ready
```

A movie without a document class gets one made by the compiler, `MainTimeline`.

## Classes for symbols

A library symbol exported for ActionScript has a class. If there is a file for that class, it is
used, and must extend what the symbol is (`MovieClip` or `Sprite` for a movie clip, `SimpleButton`
for a button, `BitmapData` for a bitmap, `Sound` for a sound). If there is none, the compiler makes
an empty class. Either way `new` makes an instance:

```as3?part
var ship:Ship = new Ship();
ship.x = 100;
addChild(ship);
```

An instance placed on the stage in the authoring tool and given a name is a variable of its
timeline by that name. With *Automatically declare stage instances* on, as it is by default, the
compiler declares it for you; with it off, a class of your own has to declare a `public var` for
each.

## The order things run in

When the playhead moves to a frame, the player:

1. dispatches `Event.ENTER_FRAME`;
2. makes the instances that begin there, running their constructors, and dispatches
   `Event.FRAME_CONSTRUCTED`;
3. runs the frame scripts that are due;
4. dispatches `Event.EXIT_FRAME`, draws the stage, and dispatches `Event.RENDER` to listeners
   if `stage.invalidate()` was called.

Between frames it dispatches the events of the mouse, keyboard, timers and loading.

Only one script runs at a time, and nothing is drawn or loaded until it has ended. A loop that
waits for something to change on the screen therefore never ends; the player stops a script after
15 seconds, unless the movie says otherwise.

## Strict and standard mode

Publish Settings has two switches for the compiler:

- **Strict mode** checks types and names while compiling. A misspelt method, a wrong argument or
  a text put in a number is an error, and there is no movie.
- **Warnings mode** also reports what compiles but is probably wrong.

With strict mode off ("standard mode") the same mistakes are found only when the code runs, as
[run-time errors](errors.md#run-time-errors), or converted away silently:

```as3?loose
var n:int = "12";
trace(n + 1);
```

```text?output
13
```

Leave both on. This manual assumes strict mode unless it says otherwise.

## When something goes wrong

A failure while the movie plays is an *error object* that is thrown. If no code catches it, the
script that was running is abandoned there, and the movie goes on with the next one. The debug
player and Test Movie show the message; the ordinary player says nothing.

```as3
trace("before");
var o:Object = null;
trace(o.width);
trace("never reached");
```

```text?output
before
TypeError: Error #1009: Cannot access a property or method of a null object reference.
	at manual_fla::MainTimeline/frame1()
```

The lines that begin with `at` tell where it happened: the package, the class and the method, the
innermost first. See [Errors](errors.md).
