# Sound

The classes in `flash.media` that play sound and record it. For video see [Video](video.md).

```as3
import flash.events.*;
import flash.media.*;
import flash.net.URLRequest;

var music:Sound = new Sound();
music.addEventListener(IOErrorEvent.IO_ERROR, function(event:IOErrorEvent):void {
  trace("Not found");
});
music.load(new URLRequest("music.mp3"));
var channel:SoundChannel = music.play();
```

Three objects share the work: a `Sound` holds the sound itself, each `play()` gives a
`SoundChannel` for that one playing, and a `SoundTransform` sets the volume.

## The class Sound

It comes from an MP3 file, from the library, or from a script. A sound in the library with the
class `Beep` is made with `new Beep()`.

| Member | Is |
|---|---|
| `new Sound(stream:URLRequest = null, context:SoundLoaderContext = null)` | With a request it starts loading |
| `load(stream:URLRequest, context:SoundLoaderContext = null):void` | Loads an MP3 file. Each object can do so once (`IllegalOperationError` 2037) |
| `play(startTime:Number = 0, loops:int = 0, sndTransform:SoundTransform = null):SoundChannel` | Plays, from a time in milliseconds, so many times; 0 is once like 1 |
| `close():void` | Stops loading; an `IOError` (2029) if it isn't |
| `length:Number` | The length in milliseconds of what has arrived (read only) |
| `bytesLoaded:uint`, `bytesTotal:int` | (read only) |
| `isBuffering:Boolean` | Whether it waits for more data (read only) |
| `url:String` | Where it came from (read only) |
| `id3:ID3Info` | Facts from the file; there after `Event.ID3` (read only) |
| `extract(target:ByteArray, length:Number, startPosition:Number = -1):Number` | Writes samples into a `ByteArray` (10); see [below](#samples) |
| `isURLInaccessible:Boolean` | Whether the browser hid the address after a redirection (10.1, read only) |

- It can be played while it loads. Playing it several times at once gives several channels.
- `play()` gives `null` if there is no sound device, or if 32 sounds play already. Test for it.
- `play()` on a `Sound` that has nothing and loads nothing is an `ArgumentError` (2068).
- When `loops` is more than 1, each round begins at `startTime`.

Events: `Event.OPEN`, `ProgressEvent.PROGRESS`, `Event.ID3`, `Event.COMPLETE` when it is *loaded*,
`IOErrorEvent.IO_ERROR`, and `SampleDataEvent.SAMPLE_DATA`.

`new SoundLoaderContext(bufferTime:Number = 1000, checkPolicyFile:Boolean = false)` says how many
milliseconds to load before playing, and whether to get another domain's
[policy file](system.md#security) first, which `id3`, `extract()` and `computeSpectrum()` need.

`ID3Info` has `songName`, `artist`, `album`, `track`, `year`, `genre` and `comment`, all strings or
`null`. The other fields of newer files are there under their own four letters, such as `TIT2` for
the title and `TBPM` for the beats a minute.

## SoundChannel

| Member | Is |
|---|---|
| `stop():void` | Stops for good; `play()` makes a new channel |
| `position:Number` | How far it is, in milliseconds (read only) |
| `soundTransform:SoundTransform` | The volume and balance |
| `leftPeak:Number`, `rightPeak:Number` | How loud it is just now, 0 to 1 (read only) |

`Event.SOUND_COMPLETE` comes when it has ended, not after `stop()`. There is no pause; remember the
position:

```as3?part
var at:Number = 0;

function pause():void {
  at = channel.position;
  channel.stop();
}

function resume():void {
  channel = music.play(at);
}
```

## SoundTransform

Volume and balance: of a channel, a [clip or button](display.md) with its sounds, a microphone, a
video stream, or everything.

```as3
import flash.media.SoundTransform;

var quiet:SoundTransform = new SoundTransform(0.5, -1);
trace(quiet.volume, quiet.rightToRight);
this.soundTransform = quiet;
```

```text?output
0.5 0
```

| Member | Is |
|---|---|
| `new SoundTransform(vol:Number = 1, panning:Number = 0)` | |
| `volume:Number` | 0 silent, 1 as recorded; more is louder |
| `pan:Number` | -1 left, 0 middle, 1 right |
| `leftToLeft:Number`, `leftToRight:Number`, `rightToLeft:Number`, `rightToRight:Number` | How much of each side of the sound goes to each side, 0 to 1. Setting `pan` changes these |

`channel.soundTransform` gives a copy: change that, then assign it again.

## SoundMixer

All sounds together; everything is static.

| Member | Is |
|---|---|
| `SoundMixer.stopAll():void` | Stops all sounds; those in the timeline go on at the next frame that has them |
| `SoundMixer.soundTransform:SoundTransform` | The volume of everything |
| `SoundMixer.bufferTime:int` | How many seconds of a streaming sound in the timeline are loaded ahead; 5 at first |
| `SoundMixer.computeSpectrum(outputArray:ByteArray, FFTMode:Boolean = false, stretchFactor:int = 0):void` | What sounds now: 512 numbers for `readFloat()`, 256 for the left side, then the right. The wave, from -1 to 1, or with `FFTMode` the strength of each pitch. A `stretchFactor` of 1, 2... halves the sample rate each time |
| `SoundMixer.areSoundsInaccessible():Boolean` | Whether some sounds are from domains that don't let scripts look at them, so that `computeSpectrum()` would be an error |

```as3
import flash.events.Event;
import flash.media.SoundMixer;
import flash.utils.ByteArray;

var wave:ByteArray = new ByteArray();
addEventListener(Event.ENTER_FRAME, draw);

function draw(event:Event):void {
  SoundMixer.computeSpectrum(wave);
  graphics.clear();
  graphics.lineStyle(1, 0x3366CC);
  graphics.moveTo(0, 100);
  for (var x:int = 0; x < 256; x++) {
    graphics.lineTo(x, 100 - wave.readFloat() * 80);
  }
}
```

## Samples

From player 10 a script can make sound itself. Play a `Sound` that has loaded nothing, and listen
to `SampleDataEvent.SAMPLE_DATA`: each time write 2048 to 8192 samples into `event.data`, each as two
numbers from -1 to 1, left and right, 44,100 a second. Writing fewer than 2048 ends the sound.
`event.position` counts the samples so far.

```as3
import flash.events.SampleDataEvent;
import flash.media.Sound;

var tone:Sound = new Sound();
tone.addEventListener(SampleDataEvent.SAMPLE_DATA, onSamples);
tone.play();

function onSamples(event:SampleDataEvent):void {
  for (var i:int = 0; i < 4096; i++) {
    var value:Number = Math.sin((event.position + i) / 44100 * 440 * 2 * Math.PI) * 0.2;
    event.data.writeFloat(value);
    event.data.writeFloat(value);
  }
}
```

What is written sounds a little later, half a second or so.

`extract()` gives samples of a loaded sound in the same form, 8 bytes each. `startPosition` is
counted in samples; with -1 it goes on where the last call ended. It returns how many it wrote, 0
at the end. With both you can change a sound while it plays.

## Microphone

```as3
import flash.events.*;
import flash.media.Microphone;

var mic:Microphone = Microphone.getMicrophone();
if (mic == null) {
  trace("No microphone");
} else {
  mic.setLoopBack(true);
  mic.addEventListener(ActivityEvent.ACTIVITY, function(event:ActivityEvent):void {
    trace(event.activating ? "talking" : "silent");
  });
}
```

The player asks the user for permission when it is used: attached to a
[`NetStream`](video.md#netstream), with `setLoopBack()`, or with a listener for its samples.

| Member | Is |
|---|---|
| `Microphone.getMicrophone(index:int = -1):Microphone` | The microphone, or `null`; -1 for the one the user has chosen (static) |
| `Microphone.names:Array`, `Microphone.isSupported:Boolean` | The names of all; whether the device can have one (10.1) (static) |
| `setLoopBack(state:Boolean = true):void` | Whether it is heard from the speakers |
| `gain:Number` | How much it amplifies, 0 to 100; 50 at first |
| `rate:int` | The sample rate in kHz: 5, 8, 11, 22 or 44 |
| `setSilenceLevel(silenceLevel:Number, timeout:int = -1):void` | What counts as silence, 0 to 100, and for how many milliseconds before it is reported |
| `silenceLevel:Number`, `silenceTimeout:int` | These two (read only) |
| `setUseEchoSuppression(useEchoSuppression:Boolean):void`, `useEchoSuppression:Boolean` | Against echoes from the speakers |
| `soundTransform:SoundTransform` | How loud `setLoopBack()` is |
| `activityLevel:Number` | How loud it is, 0 to 100; -1 before it is used (read only) |
| `index:int`, `name:String` | Which one it is (read only) |
| `muted:Boolean` | Whether the user has refused (read only) |
| `codec:String` | `SoundCodec.NELLYMOSER`, or `SoundCodec.SPEEX` for speech (10) |
| `encodeQuality:int`, `framesPerPacket:int` | For Speex: 0 to 10, and how many pieces are sent at once (10) |
| `enableVAD:Boolean`, `noiseSuppressionLevel:int` | For Speex: whether silence is left out, and how many decibels noise is lowered (10.1) |

Events: `ActivityEvent.ACTIVITY`; `StatusEvent.STATUS` with the `code` `"Microphone.Muted"` or
`"Microphone.Unmuted"` when the user has decided; and from 10.1 `SampleDataEvent.SAMPLE_DATA`, whose
`data` holds what was recorded, one number a sample.

SplashCraft's own player has no microphone.
