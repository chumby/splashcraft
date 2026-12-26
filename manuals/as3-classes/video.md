# Video and Cameras

To play a video file (FLV; from player 9.0.115 also H.264 in MP4) three objects work together: a
`NetConnection`, a `NetStream` for the file, and a `Video` that shows it.

```as3
import flash.events.*;
import flash.media.Video;
import flash.net.*;

var connection:NetConnection = new NetConnection();
connection.connect(null);

var stream:NetStream = new NetStream(connection);
stream.client = {onMetaData: onMetaData};
stream.addEventListener(NetStatusEvent.NET_STATUS, onStatus);

var screen:Video = new Video(320, 240);
screen.attachNetStream(stream);
addChild(screen);
stream.play("film.flv");

function onMetaData(info:Object):void {
  screen.width = info.width;
  screen.height = info.height;
  trace("Seconds:", info.duration);
}

function onStatus(event:NetStatusEvent):void {
  if (event.info.code == "NetStream.Play.Stop") trace("The end");
  if (event.info.code == "NetStream.Play.StreamNotFound") trace("No such file");
}
```

The `FLVPlayback` component does all this with controls.

## NetConnection

In `flash.net`, as `NetStream`.

| Member | Is |
|---|---|
| `new NetConnection()` | |
| `connect(command:String, ...arguments):void` | `null` for files from a disk or web server; else a media server's address, `"rtmp://..."`, or `"http://..."` for a server with remoting |
| `close():void` | Ends it |
| `connected:Boolean`, `uri:String` | Whether it is connected, and to what (read only) |
| `client:Object` | The object whose functions the server can call; at first the connection itself |
| `call(command:String, responder:Responder, ...arguments):void` | Calls a function on the server |
| `addHeader(operation:String, mustUnderstand:Boolean = false, param:Object = null):void` | Adds a header to such calls |
| `objectEncoding:uint` | [`ObjectEncoding`](connections.md#objects-as-bytes); set it before connecting (`ReferenceError` 1074) |
| `NetConnection.defaultObjectEncoding:uint` | The same for new ones (static) |
| `proxyType:String` | How to reach the server through a proxy: `"none"`, `"HTTP"`, `"CONNECT"`, `"CONNECTOnly"` or `"best"` |
| `protocol:String` | How it is connected, as `"rtmp"` (10, read only) |
| `connectedProxyType:String`, `usingTLS:Boolean` | (read only) |

`protocol`, `connectedProxyType` and `usingTLS` are an `ArgumentError` (2126) without a connection.

Its event `NetStatusEvent.NET_STATUS` brings news in `info.code`: `"NetConnection.Connect.Success"`,
`"NetConnection.Connect.Failed"`, `"NetConnection.Connect.Rejected"`,
`"NetConnection.Connect.Closed"`, `"NetConnection.Call.Failed"`; `info.level` is `"status"` or
`"error"`. After `connect(null)` the success comes at once, before `connect()` returns.

`new Responder(result:Function, status:Function = null)` holds the functions for the answer to
`call()`, and for a fault.

## NetStream

| Member | Is |
|---|---|
| `new NetStream(connection:NetConnection, peerID:String = "connectToFMS")` | The connection has to be connected (`ArgumentError` 2126). For `peerID` see [Between Players](peers.md) |
| `play(...arguments):void` | Plays a file: its address. For a stream on a media server: the name, the start (-2 live or else recorded, -1 live, or seconds), the length (-1 for all), and whether to clear the play list |
| `pause():void`, `resume():void`, `togglePause():void` | |
| `seek(offset:Number):void` | Jumps to the key frame near that second |
| `close():void` | Stops, and forgets the file. The video keeps the last picture |
| `time:Number` | How far it has played, in seconds (read only) |
| `soundTransform:SoundTransform` | The [volume](sound.md#soundtransform) |
| `client:Object` | The object whose functions are called with data from the file; not `null` |
| `bufferTime:Number` | How many seconds to load before playing; at least 0.1 |
| `bufferLength:Number` | How many are loaded ahead (read only, as all below) |
| `bytesLoaded:uint`, `bytesTotal:uint` | How much has arrived |
| `currentFPS:Number`, `decodedFrames:uint` | Frames shown a second, and in all |
| `videoCodec:uint`, `audioCodec:uint` | The formats in the file. Video: 2 Sorenson H.263, 3 screen video, 4 VP6, 5 VP6 with alpha, 7 H.264. Sound: 2 MP3, 6 Nellymoser, 10 AAC, 11 Speex |
| `info:NetStreamInfo` | Figures about the stream (10) |
| `checkPolicyFile:Boolean` | Whether to get another domain's policy file first, needed to draw the video into a `BitmapData` (can be set) |

There is no length property: it comes with `onMetaData`, if the file has it.

Functions of `client` that are called, each with an object:

| Function | |
|---|---|
| `onMetaData(info)` | Facts from the file: `duration`, `width`, `height`, `framerate`... |
| `onCuePoint(info)` | At a cue point in the file: `name`, `time`, `type`, `parameters` |
| `onPlayStatus(info)` | From media servers: `info.code` is `"NetStream.Play.Complete"` or `"NetStream.Play.Switch"` |
| `onImageData(info)`, `onTextData(info)`, `onXMPData(info)` | Pictures and texts in the file |

If a file calls a function that isn't there, that is an `AsyncErrorEvent.ASYNC_ERROR`.

The codes of `NetStatusEvent.NET_STATUS`:

| `info.code` | |
|---|---|
| `"NetStream.Play.Start"`, `"NetStream.Play.Stop"` | It begins, it has ended |
| `"NetStream.Play.StreamNotFound"` | No such file |
| `"NetStream.Play.FileStructureInvalid"`, `"NetStream.Play.NoSupportedTrackFound"` | Not a file it can play |
| `"NetStream.Buffer.Full"`, `"NetStream.Buffer.Empty"` | Enough is loaded, or too little |
| `"NetStream.Buffer.Flush"` | All has arrived |
| `"NetStream.Pause.Notify"`, `"NetStream.Unpause.Notify"` | |
| `"NetStream.Seek.Notify"`, `"NetStream.Seek.InvalidTime"` | It has jumped; that part isn't loaded |

### Sending, with a media server

| Member | Is |
|---|---|
| `publish(name:String = null, type:String = null):void` | Sends a stream: `"live"`, `"record"` or `"append"` |
| `attachAudio(microphone:Microphone):void`, `attachCamera(theCamera:Camera, snapshotMilliseconds:int = -1):void` | What to send |
| `send(handlerName:String, ...arguments):void` | Calls a function in all that watch |
| `receiveAudio(flag:Boolean):void`, `receiveVideo(flag:Boolean):void`, `receiveVideoFPS(FPS:Number):void` | Whether to get sound, pictures, and how many |
| `liveDelay:Number` | Seconds the picture is behind (read only) |
| `objectEncoding:uint` | From the connection (read only) |

### From player 10

| Member | Is |
|---|---|
| `play2(param:NetStreamPlayOptions):void` | Switches to another version of the stream without a gap |
| `appendBytes(bytes:ByteArray):void`, `appendBytesAction(netStreamAppendBytesAction:String):void` | Plays FLV data given by the script, after `play(null)` (10.1) |
| `step(frames:int):void`, `inBufferSeek:Boolean` | Goes a few frames on or back; jumps within what is loaded (10.1) |
| `bufferTimeMax:Number`, `maxPauseBufferTime:Number`, `backBufferTime:Number`, `backBufferLength:Number` | More about loading ahead, while pausing (600), and what is kept behind (30) (10.1) |
| `audioSampleAccess:Boolean`, `videoSampleAccess:Boolean` | Whether scripts may look at a server's stream |
| `attach(connection:NetConnection):void` | Goes on with another connection (10.1) |
| `audioReliable:Boolean`, `videoReliable:Boolean`, `dataReliable:Boolean` | Whether lost data is sent again; `true` at first |

`NetStreamPlayOptions` has `streamName:String`, `oldStreamName:String`, `start:Number`,
`len:Number`, `offset:Number` and `transition:String`, one of `NetStreamPlayTransitions`: `APPEND`,
`APPEND_AND_WAIT`, `RESET`, `RESUME`, `STOP`, `SWAP`, `SWITCH`.

`NetStreamAppendBytesAction` has `RESET_BEGIN` for a new file, `RESET_SEEK` after a jump, and
`END_SEQUENCE`.

`NetStreamInfo` has only numbers, all read only: `byteCount`, `audioByteCount`, `videoByteCount`,
`dataByteCount`; the same with `BytesPerSecond` (`currentBytesPerSecond`, `maxBytesPerSecond`,
`playbackBytesPerSecond`, `audioBytesPerSecond`, `videoBytesPerSecond`, `dataBytesPerSecond`); what
is loaded ahead, in seconds as `audioBufferLength`, `videoBufferLength` and `dataBufferLength`, in
bytes as `audioBufferByteLength`, `videoBufferByteLength` and `dataBufferByteLength`; `droppedFrames`,
`audioLossRate`, `videoLossRate` and `SRTT`. `toString()` gives them all as text.

`pause()`, `seek()`, `soundTransform` and the rest of the first table work in SplashCraft's own
player; sending, `play2()`, `step()` and `appendBytes()` don't.

## Video

A display object. It comes from a script, or from the library: *New Video* in the Library panel's
menu.

| Member | Is |
|---|---|
| `new Video(width:int = 320, height:int = 240)` | |
| `attachNetStream(netStream:NetStream):void` | Shows a stream; `null` ends it |
| `attachCamera(camera:Camera):void` | Shows a camera; `null` ends it |
| `clear():void` | Removes the picture last shown |
| `videoWidth:int`, `videoHeight:int` | The size of the video itself in pixels, 0 until it is known (read only) |
| `smoothing:Boolean` | Whether it is smoothed when scaled; `false` at first |
| `deblocking:int` | How block edges are softened: 0 as the player thinks best, 1 not, 2 to 5 more and more |

`width` and `height` are the size it is shown in, and don't follow the video by themselves.

## StageVideo

From player 10.2: video that the graphics hardware draws, behind everything on the stage. It takes
far less work, but can't be turned, filtered or made transparent. `stage.stageVideos` lists what
there is, after the stage's event `StageVideoAvailabilityEvent.STAGE_VIDEO_AVAILABILITY` with the
`availability` `StageVideoAvailability.AVAILABLE`.

| Member | Is |
|---|---|
| `attachNetStream(netStream:NetStream):void` | Shows a stream |
| `viewPort:Rectangle` | Where on the stage; it shows nothing before this is set |
| `zoom:Point`, `pan:Point` | How far it is enlarged, 1 to 16, and moved, -1 to 1 |
| `depth:int` | Which of several lies in front |
| `videoWidth:int`, `videoHeight:int`, `colorSpaces:Vector.<String>` | (read only) |

`StageVideoEvent.RENDER_STATE` has a `status`: `VideoStatus.ACCELERATED`, `SOFTWARE` or
`UNAVAILABLE`. SplashCraft's own player has none: `stageVideos` is empty.

## Camera

```as3
import flash.media.*;

var cam:Camera = Camera.getCamera();
if (cam == null) {
  trace("No camera");
} else {
  cam.setMode(320, 240, 15);
  var view:Video = new Video();
  view.attachCamera(cam);
  addChild(view);
}
```

The player asks the user for permission when it is attached. SplashCraft's own player has no
cameras.

| Member | Is |
|---|---|
| `Camera.getCamera(name:String = null):Camera` | The camera, or `null`; `name` is its *index* as text, such as `"0"` (static) |
| `Camera.names:Array`, `Camera.isSupported:Boolean` | The names of all; whether the device can have one (10.1) (static) |
| `setMode(width:int, height:int, fps:Number, favorArea:Boolean = true):void` | The wanted size and speed; the nearest possible is used |
| `setQuality(bandwidth:int, quality:int):void` | For sending: bytes a second, and 1 to 100; 0 lets the player choose |
| `setMotionLevel(motionLevel:int, timeout:int = 2000):void` | How much movement counts as activity, 0 to 100, and after how many milliseconds of none it ends |
| `setKeyFrameInterval(keyFrameInterval:int):void` | Every how many frames a full one is sent |
| `setLoopback(compress:Boolean = false):void` | Whether the picture shows as it would be sent |
| `setCursor(value:Boolean):void` | Whether the mouse pointer is in the picture, for programs that act as a camera |
| `width:int`, `height:int`, `fps:Number`, `currentFPS:Number` | What it does now (read only, as all below) |
| `bandwidth:int`, `quality:int`, `motionLevel:int`, `motionTimeout:int`, `keyFrameInterval:int`, `loopback:Boolean` | What was set |
| `activityLevel:Number` | How much moves, 0 to 100 |
| `index:int`, `name:String` | Which camera it is |
| `muted:Boolean` | Whether the user has refused |

Events: `ActivityEvent.ACTIVITY` when movement begins or ends, and `StatusEvent.STATUS` with the
`code` `"Camera.Muted"` or `"Camera.Unmuted"`.

`flash.media.scanHardware()` looks for new cameras and microphones.
