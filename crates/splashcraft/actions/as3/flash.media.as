// flash.media.as — sound, video, camera and microphone.
// SplashCraft Actions panel data: ActionScript 3.0 API (original work, MIT OR Apache-2.0).
package flash.media {
// A sound loaded from an MP3 file, a library sound, or one generated from sample data.
class Sound extends EventDispatcher {
	var bytesLoaded:uint;
	var bytesTotal:int;
	// The ID3 tags of a loaded MP3.
	var id3:ID3Info;
	var isBuffering:Boolean;
	var isURLInaccessible:Boolean;
	// The length of the sound in milliseconds.
	var length:Number;
	var url:String;
	function Sound(stream:URLRequest = null, context:SoundLoaderContext = null);
	function close():void;
	function extract(target:ByteArray, length:Number, startPosition:Number = -1):Number;
	// Starts loading an MP3 file from a URL.
	function load(stream:URLRequest, context:SoundLoaderContext = null):void;
	// Plays the sound and returns the channel it plays on.
	function play(startTime:Number = 0, loops:int = 0, sndTransform:SoundTransform = null):SoundChannel;
	event complete:Event;
	event id3:Event;
	event ioError:IOErrorEvent;
	event open:Event;
	event progress:ProgressEvent;
	event sampleData:SampleDataEvent;
}
// One playing sound; use it to stop the sound or change its volume and pan.
class SoundChannel extends EventDispatcher {
	var leftPeak:Number;
	// The playback position in milliseconds.
	var position:Number;
	var rightPeak:Number;
	// The volume and pan of this channel.
	var soundTransform:SoundTransform;
	// Stops this channel.
	function stop():void;
	event soundComplete:Event;
}
// Volume and panning settings.
class SoundTransform {
	var leftToLeft:Number;
	var leftToRight:Number;
	// Left-right balance, from -1 (left) to 1 (right).
	var pan:Number;
	var rightToLeft:Number;
	var rightToRight:Number;
	// Volume, from 0 (silent) to 1 (full).
	var volume:Number;
	function SoundTransform(vol:Number = 1, panning:Number = 0);
}
// Global sound control for the whole SWF.
class SoundMixer {
	static var bufferTime:int;
	// The volume and pan applied to all sounds.
	static var soundTransform:SoundTransform;
	static function areSoundsInaccessible():Boolean;
	static function computeSpectrum(outputArray:ByteArray, FFTMode:Boolean = false, stretchFactor:int = 0):void;
	// Stops all sounds playing.
	static function stopAll():void;
}
// Buffering and policy-file settings for loading a Sound.
class SoundLoaderContext {
	var bufferTime:Number;
	var checkPolicyFile:Boolean;
	function SoundLoaderContext(bufferTime:Number = 1000, checkPolicyFile:Boolean = false);
}
// The ID3 tags of an MP3 file.
class ID3Info {
	var album:String;
	var artist:String;
	var comment:String;
	var genre:String;
	var songName:String;
	var track:String;
	var year:String;
}
// A display object that shows video from a NetStream or Camera.
class Video extends DisplayObject {
	var deblocking:int;
	// Whether the video is smoothed when scaled.
	var smoothing:Boolean;
	var videoHeight:int;
	var videoWidth:int;
	function Video(width:int = 320, height:int = 240);
	// Shows live video from a camera.
	function attachCamera(camera:Camera):void;
	// Shows video from a stream.
	function attachNetStream(netStream:NetStream):void;
	function clear():void;
}
// A camera attached to the user's computer.
class Camera extends EventDispatcher {
	var activityLevel:Number;
	var bandwidth:int;
	var currentFPS:Number;
	var fps:Number;
	var height:int;
	var index:int;
	static var isSupported:Boolean;
	var keyFrameInterval:int;
	var loopback:Boolean;
	var motionLevel:int;
	var motionTimeout:int;
	var muted:Boolean;
	var name:String;
	static var names:Array;
	var quality:int;
	var width:int;
	// Returns a camera, the default one if no name is given.
	static function getCamera(name:String = null):Camera;
	function setKeyFrameInterval(keyFrameInterval:int):void;
	function setLoopback(compress:Boolean = false):void;
	function setMode(width:int, height:int, fps:Number, favorArea:Boolean = true):void;
	function setMotionLevel(motionLevel:int, timeout:int = 2000):void;
	function setQuality(bandwidth:int, quality:int):void;
	event activity:ActivityEvent;
	event status:StatusEvent;
}
// A microphone attached to the user's computer.
class Microphone extends EventDispatcher {
	var activityLevel:Number;
	var codec:String;
	var enableVAD:Boolean;
	var encodeQuality:int;
	var framesPerPacket:int;
	// The amplification of the microphone signal, from 0 to 100.
	var gain:Number;
	var index:int;
	static var isSupported:Boolean;
	var muted:Boolean;
	var name:String;
	static var names:Array;
	var noiseSuppressionLevel:int;
	var rate:int;
	var silenceLevel:Number;
	var silenceTimeout:int;
	var soundTransform:SoundTransform;
	var useEchoSuppression:Boolean;
	// Returns a microphone, the default one if no index is given.
	static function getMicrophone(index:int = -1):Microphone;
	function setLoopBack(state:Boolean = true):void;
	function setSilenceLevel(silenceLevel:Number, timeout:int = -1):void;
	function setUseEchoSuppression(useEchoSuppression:Boolean):void;
	event activity:ActivityEvent;
	event sampleData:SampleDataEvent;
	event status:StatusEvent;
}
// Audio codecs for Microphone.codec.
class SoundCodec {
	static const NELLYMOSER:String;
	static const SPEEX:String;
}
// Video rendered by the GPU behind the display list (SWF Player 10.2).
class StageVideo extends EventDispatcher {
	var colorSpaces:Vector;
	var depth:int;
	var pan:Point;
	var videoHeight:int;
	var videoWidth:int;
	var viewPort:Rectangle;
	var zoom:Point;
	function attachNetStream(netStream:NetStream):void;
	event renderState:StageVideoEvent;
}
}
