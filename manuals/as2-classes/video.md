# Video, camera and microphone

To play a video file (FLV; from player 9.0.115 also H.264 in MP4) three objects work together: a
`NetConnection`, a `NetStream` for the file, and a `Video` on the stage that shows it.

```as?part
var connection:NetConnection = new NetConnection();
connection.connect(null);
var stream:NetStream = new NetStream(connection);
stream.onStatus = function(info) {
  if (info.code == "NetStream.Play.Stop") trace("The end");
};
stream.onMetaData = function(info) {
  screen_video._width = info.width;
  screen_video._height = info.height;
};
screen_video.attachVideo(stream);
stream.play("film.flv");
```

`screen_video` is a video instance: *New Video* in the Library panel's menu, then put it on the
stage. Scripts can't make one. The `FLVPlayback` component does all this with controls.

## NetConnection

| Member | Is |
|---|---|
| `new NetConnection()` | |
| `connect(uri:String):Boolean` | `null` for files from a disk or web server; else a media server's address, `"rtmp://..."` |
| `close()` | Ends it |
| `call(method:String, result:Object, [argument...])` | Calls a function on the server |
| `addHeader(name:String, required:Boolean, value:Object)` | Adds a header to such calls |
| `isConnected:Boolean`, `uri:String` | Whether it is connected, to what (read only) |
| `protocol:String` | How, for example `"rtmp"` (player 10, read only) |
| `onStatus(info:Object)` | Called with news; `info.code` is for example `"NetConnection.Connect.Success"`, `info.level` `"status"` or `"error"` |
| `onResult(result:Object)` | A function you give the *result object* of `call()`; gets the answer |

## NetStream

| Member | Is |
|---|---|
| `new NetStream(connection:NetConnection)` | |
| `play(name:Object, [start:Number], [length:Number], [reset:Object])` | Plays a file or stream |
| `pause([flag:Boolean])` | Pauses with `true`, goes on with `false`, switches without |
| `seek(seconds:Number)` | Jumps to the key frame near that time |
| `close()` | Stops |
| `setBufferTime(seconds:Number)` | How much to load before playing; 0.1 at first |
| `time:Number` | How far it has played, in seconds (read only, as all to `bufferTime`) |
| `bytesLoaded:Number`, `bytesTotal:Number` | How much has arrived |
| `currentFps:Number` | Frames shown a second |
| `bufferLength:Number`, `bufferTime:Number` | Seconds loaded ahead; and wanted |
| `checkPolicyFile:Boolean` | Whether to get another domain's policy file first (player 9) |
| `onStatus(info:Object)` | Called with news in `info.code` |
| `onMetaData(info:Object)` | Called with facts from the file: `duration`, `width`, `height`... |
| `onCuePoint(info:Object)` | Called at a cue point in the file: `name`, `time`, `type`, `parameters` |

The usual codes: `NetStream.Play.Start`, `NetStream.Play.Stop`, `NetStream.Play.StreamNotFound`,
`NetStream.Buffer.Full`, `NetStream.Buffer.Empty`, `NetStream.Seek.Notify`,
`NetStream.Seek.InvalidTime`.

There is no length property: it comes with `onMetaData`, if the file has it.

With a media server also:

| Member | Is |
|---|---|
| `publish(name:Object, [how:String])` | Sends a stream: `"live"`, `"record"` or `"append"` |
| `attachAudio(source:Microphone)`, `attachVideo(source:Camera, [snapshot:Number])` | What to send |
| `receiveAudio(flag:Boolean)`, `receiveVideo(flag:Object)` | Whether to get sound, pictures |
| `send(handler:String, [argument...])` | Calls a function in all that watch |
| `liveDelay:Number` | Seconds the picture is behind (read only) |
| `play2(parameters:Object)`, `getInfo():Object`, `maxPauseBufferTime:Number` | Switching between streams, figures about the stream, and the buffer while pausing (player 10) |

## Video

Has most of the [display properties](display.md), and:

| Member | Is |
|---|---|
| `attachVideo(source:Object)` | Shows a `NetStream` or a `Camera`; `null` ends it |
| `clear()` | Removes the picture last shown |
| `width:Number`, `height:Number` | The size of the video itself in pixels, 0 until it is known (read only) |
| `smoothing:Boolean` | Whether it is smoothed when scaled |
| `deblocking:Number` | How block edges are softened: 0 as the player thinks best, 1 not, 2 and up more |

## Camera

```as?part
var cam:Camera = Camera.get();
if (cam == null) {
  trace("No camera");
} else {
  cam.setMode(320, 240, 15);
  screen_video.attachVideo(cam);
}
```

The player asks the user for permission.

| Member | Is |
|---|---|
| `Camera.get([index:Number]):Camera` | The camera, or `null` (static) |
| `Camera.names:Array` | The names of all (static) |
| `setMode([width:Number], [height:Number], [fps:Number], [favorArea:Boolean])` | The wanted size and speed; the nearest possible is used |
| `setQuality([bandwidth:Number], [quality:Number])` | For sending: bytes a second, and 1 to 100; 0 lets the player choose |
| `setMotionLevel([level:Number], [timeout:Number])` | How much movement counts as activity, 0 to 100, and after how many milliseconds of none it ends |
| `setKeyFrameInterval(interval:Number)`, `keyFrameInterval:Number` | Every how many frames a full one is sent |
| `setLoopback(on:Boolean)`, `loopback:Boolean` | Whether the picture shows as it would be sent |
| `width:Number`, `height:Number`, `fps:Number`, `currentFps:Number` | What it does now (read only, as all below) |
| `bandwidth:Number`, `quality:Number`, `motionLevel:Number`, `motionTimeOut:Number` | What was set |
| `activityLevel:Number` | How much moves, 0 to 100 |
| `index:Number`, `name:String` | Which camera it is |
| `muted:Boolean` | Whether the user has refused |
| `onActivity(active:Boolean)` | Called when movement begins or ends |
| `onStatus(info:Object)` | Called with `"Camera.Muted"` or `"Camera.Unmuted"` in `info.code` |

## Microphone

| Member | Is |
|---|---|
| `Microphone.get([index:Number]):Microphone` | The microphone, or `null` (static) |
| `Microphone.names:Array` | The names of all (static) |
| `setGain(gain:Number)`, `gain:Number` | How much it amplifies, 0 to 100 |
| `setRate(rate:Number)`, `rate:Number` | The sample rate in kHz: 5, 8, 11, 22 or 44 |
| `setSilenceLevel(level:Number, [timeout:Number])` | What counts as silence, 0 to 100, and for how many milliseconds before it is reported |
| `silenceLevel:Number`, `silenceTimeOut:Number` | These two (read only) |
| `setUseEchoSuppression(on:Boolean)`, `useEchoSuppression:Boolean` | Against echoes from the speakers |
| `activityLevel:Number` | How loud it is, 0 to 100; -1 before it is used (read only) |
| `index:Number`, `name:String`, `muted:Boolean` | As for the camera |
| `setCodec(name:String)`, `setEncodeQuality(quality:Number)`, `setFramesPerPacket(frames:Number)` | How speech is encoded (player 10) |
| `onActivity(active:Boolean)`, `onStatus(info:Object)` | As for the camera |

To hear or watch it, attach it to a clip:

```as?part
var mic:Microphone = Microphone.get();
this.attachAudio(mic);
onEnterFrame = function() {
  meter_mc._yscale = mic.activityLevel;
};
```
