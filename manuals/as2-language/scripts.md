# Scripts and movies

A movie has no main program. Its code is a set of scripts attached to parts of the movie, and
each runs when the player reaches that part or when something happens to it.

## Where code goes

| Place | What it holds | When it runs |
|---|---|---|
| A keyframe | Any statements | Each time the playhead enters the frame |
| A button instance | `on (...)` handlers only | When the event happens |
| A movie clip instance | `on (...)` and `onClipEvent (...)` handlers only | When the event happens |
| A class file (`.as`) | One class or interface | Its definition runs once, before the first frame that uses it |
| An included file (`.as`) | Any statements | As though they stood where `#include` is |

Scripts on keyframes are the usual place. Handlers on instances still work, but the same can be
written in a frame script with [handler methods](handlers.md#handler-methods), which keeps the
code together.

## Timelines are objects

Each movie clip on the stage, the main timeline included, is an object of the class `MovieClip`
with a timeline of its own. A frame script runs as if it were a method of the clip whose timeline
it is on: `this` is that clip, and the variables the script declares are the clip's properties.

```as
var score = 10;
trace(this.score);
trace(this == _root);
```

```text?output
10
true
```

Scripts reach other timelines by path:

| Path | Means |
|---|---|
| `this` | The timeline (or object) the code runs for |
| `_parent` | The clip that contains this one |
| `_root` | The main timeline of the movie |
| `_level0`, `_level1`... | The main timeline of the movie loaded in that level |
| `_global` | The object that holds global names; not a timeline |
| `clip_mc.inner_mc` | An instance by its name, and one inside it |

## The order things run in

For each frame, the player:

1. places and removes the instances the timeline says;
2. runs the definitions of classes the movie first needs in this frame, and `#initclip` blocks;
3. runs the frame scripts that are due, layer by layer in the order of publishing
   (*Load order* in Publish Settings: bottom up, or top down);
4. shows the result.

Clips that play run their own frame scripts in the same pass. Between frames the player calls
handlers for mouse, keyboard, loading and timers.

A script that runs doesn't stop for the display: nothing it moves is drawn until it has ended.
A loop that waits for something to change on the screen or to load therefore never ends. The
player stops a script that runs for too long (15 seconds, unless the movie says otherwise),
after asking the user.

## ActionScript 1.0 and 2.0

Publish Settings chooses the version of the language. Both compile to the same bytecode, and
the player can't tell which was used. With 2.0 the compiler adds:

- classes and interfaces in files of their own;
- `import` and packages;
- checking of declared types;
- ten more reserved words (`class`, `interface`, `import`, `extends`, `implements`, `dynamic`,
  `intrinsic`, `static`, `public`, `private`).

With 1.0 a declaration like `var x:Number` still compiles, but the type isn't checked.

```as?as1
var public = 5;
var x:Number = "not a number";
trace(public);
trace(x);
```

```text?output
5
not a number
```

## The SWF version

What a script does can depend on the SWF version the movie is published for, even in the same
player: names became case-sensitive in version 7, for example. Exceptions need version 7. This
manual describes versions 7 and 8 and says where earlier ones differ;
[Differences between versions](versions.md) has it all in one place.

## When something goes wrong

There are no run-time error messages. Reading a property of something that doesn't exist gives
`undefined`, calling a method that doesn't exist does nothing and gives `undefined`, and setting
a property of `undefined` is ignored:

```as
trace(noSuchThing.width);
noSuchThing.move(1, 2);
noSuchThing.width = 5;
trace("still running");
```

```text?output
undefined
still running
```

A misspelt name is therefore silent. Declared types let the compiler find many of them; `trace()`
shows the rest.
