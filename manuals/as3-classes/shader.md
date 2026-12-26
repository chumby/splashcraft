# Shaders

A shader is a small program that works out the colour of each pixel. It is written in another
language (Pixel Bender), compiled to a `.pbj` file and loaded as a `ByteArray`. The classes are in
`flash.display`, from player 10 on.

It can be a fill (`graphics.beginShaderFill()`), a line style, a blend mode (`blendShader` of a
display object), a filter (`ShaderFilter`), or work on data by itself (`ShaderJob`).

```as3
import flash.display.*;
import flash.events.Event;
import flash.net.*;

var file:URLLoader = new URLLoader();
file.dataFormat = URLLoaderDataFormat.BINARY;
file.addEventListener(Event.COMPLETE, function(e:Event):void {
  var shader:Shader = new Shader(file.data);
  shader.data.size.value = [12];
  graphics.beginShaderFill(shader);
  graphics.drawRect(0, 0, 200, 200);
  graphics.endFill();
});
file.load(new URLRequest("checks.pbj"));
```

## Shader

| Member | Is |
|---|---|
| `new Shader(code:ByteArray = null)` | |
| `byteCode:ByteArray` | The program; can only be set |
| `data:ShaderData` | Its inputs and parameters, by their names |
| `precisionHint:String` | `ShaderPrecision.FULL`, or `ShaderPrecision.FAST` for quicker and less exact sums |

`ShaderData`, made with `new ShaderData(byteCode:ByteArray)`, is dynamic: it has a `ShaderParameter`
or `ShaderInput` for each name in the program, and what the program says about itself, such as `name`.

## ShaderParameter

| Member | Is |
|---|---|
| `value:Array` | The numbers. Always a list, also for a single one |
| `type:String` | A constant of `ShaderParameterType` (read only) |
| `index:int` | Which it is, from 0 (read only) |

`ShaderParameterType` has `BOOL`, `BOOL2`, `BOOL3`, `BOOL4`, `INT`, `INT2`, `INT3`, `INT4`, `FLOAT`,
`FLOAT2`, `FLOAT3`, `FLOAT4`, `MATRIX2X2`, `MATRIX3X3` and `MATRIX4X4`: the kind, and how many
numbers. What the program says about the parameter (`minValue`, `maxValue`, `defaultValue`,
`description`) is there as properties too.

## ShaderInput

| Member | Is |
|---|---|
| `input:Object` | The picture: a `BitmapData`, `ByteArray` or `Vector.<Number>`. For filters and blend modes the player gives the first |
| `width:int`, `height:int` | Its size, needed for the last two |
| `channels:int` | How many numbers a pixel has (read only) |
| `index:int` | Which it is, from 0 (read only) |

## ShaderJob

Runs a shader on data, beside the movie, and sends `ShaderEvent.COMPLETE` when done.

| Member | Is |
|---|---|
| `new ShaderJob(shader:Shader = null, target:Object = null, width:int = 0, height:int = 0)` | |
| `shader:Shader` | The program |
| `target:Object` | Where the result goes: a `BitmapData`, `ByteArray` or `Vector.<Number>` |
| `width:int`, `height:int` | The size of the result, needed for the last two |
| `start(waitForCompletion:Boolean = false):void` | Runs it; with `true` the script waits, and there is no event |
| `cancel():void` | Breaks it off |
| `progress:Number` | How far it is, 0 to 1 (read only) |

A job that has run can't be started again: make another.
