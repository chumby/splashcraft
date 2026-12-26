# Looking for Faults

Packages that only a *debug player* has, or fills. For finding out where time and memory go, and
for tools that try movies out; not for finished movies. SplashCraft's own player has the names, but
hardly anything behind them.

## Sampling

`flash.sampler` notes, about every millisecond, which function is running, and which objects are
made and cleared away.

```as3?loose
import flash.sampler.*;

startSampling();
doTheWork();
pauseSampling();
for each (var s:Sample in getSamples()) {
    if (s.stack) {
        trace(s.time, s.stack[0].name);
    }
}
clearSamples();
```

| Function | Does |
|---|---|
| `startSampling():void`, `pauseSampling():void`, `stopSampling():void` | Begins; pauses; stops |
| `getSamples():Object` | What was noted, for `for each`; pause first |
| `getSampleCount():Number`, `clearSamples():void` | How many; forgets them |
| `setSamplerCallback(f:Function):void` | Calls the function when there is no more room (10.1) |
| `sampleInternalAllocs(b:Boolean):void` | Whether the player's own objects are noted too (10.1) |
| `getSize(o:*):Number` | How many bytes something takes |
| `getMemberNames(o:Object, instanceNames:Boolean = false):Object` | The names of its members, as `QName` objects |
| `getInvocationCount(obj:Object, qname:QName):Number` | How often a method was called |
| `getGetterInvocationCount(obj:Object, qname:QName):Number`, `getSetterInvocationCount(obj:Object, qname:QName):Number` | The same for a property's functions |
| `isGetterSetter(obj:Object, qname:QName):Boolean` | Whether a property has such functions |
| `getLexicalScopes(obj:Function):Array`, `getSavedThis(obj:Function):Object` | What a function has around it; its `this` (10.1) |
| `getMasterString(str:String):String` | The longer text a text is a part of, or `null` (10.2) |

| Class | Has |
|---|---|
| `Sample` | `time:Number` in microseconds, `stack:Array` of `StackFrame` or `null` |
| `NewObjectSample` | A new object: also `id:Number`, `type:Class`, `object:*` if it is still there, `size:Number` |
| `DeleteObjectSample` | One cleared away: also `id:Number`, `size:Number` |
| `StackFrame` | `name:String`, `file:String`, `line:uint`, `scriptID:Number`, `toString():String` |

## Tracing calls

`flash.trace.Trace` writes every call that is made.

| Member | Is |
|---|---|
| `Trace.setLevel(l:int, target:int = 2):*`, `Trace.getLevel(target:int = 2):int` | How much: `Trace.OFF`, `METHODS`, `METHODS_WITH_ARGS`, `METHODS_AND_LINES`, `METHODS_AND_LINES_WITH_ARGS`. `target` is `Trace.FILE` (1) or `Trace.LISTENER` (2) |
| `Trace.setListener(f:Function):*`, `Trace.getListener():Function` | The function that gets each call: file, line, method, arguments |

## Others

| Function | Does |
|---|---|
| `flash.debugger.enterDebugger():void` | Stops in the debugger, as a breakpoint does |
| `flash.profiler.showRedrawRegions(on:Boolean, color:uint = 0xFF0000):void` | Draws a frame around everything that is drawn anew |
| `flash.profiler.profile(on:Boolean):void` | Switches profiling on or off |

## Trying movies out

`flash.automation` (10.1) plays a user. It works only where the player's settings allow it.

`new ActionGenerator()` has `generateAction(action:AutomationAction):void` and
`generateActions(actions:Array):void`. `AutomationAction` is the base of both kinds of action, with
`type:String`:

| Action | |
|---|---|
| `new MouseAutomationAction(type:String, stageX:Number = 0, stageY:Number = 0, delta:int = 0)` | `MouseAutomationAction.MOUSE_DOWN`, `MOUSE_MOVE`, `MOUSE_UP`, `MOUSE_WHEEL`, `MIDDLE_MOUSE_DOWN`, `MIDDLE_MOUSE_UP`, `RIGHT_MOUSE_DOWN`, `RIGHT_MOUSE_UP` |
| `new KeyboardAutomationAction(type:String, keyCode:uint = 0)` | `KeyboardAutomationAction.KEY_DOWN`, `KEY_UP` |

`new StageCapture()` takes pictures of the stage into files: `capture(type:String):void` with
`StageCapture.CURRENT`, `NEXT` or `MULTIPLE`, `cancel():void`, `clipRect:Rectangle` and
`fileNameBase:String`. It sends `StageCaptureEvent.CAPTURE`, with `url:String` and `checksum:uint`,
and the `clone()` and `toString()` of every event.
`Configuration.testAutomationConfiguration:String` (static, read only) says how it is set up.
