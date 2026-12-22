// flash.net.as — loading, sending and streaming over the network, and local storage.
// SplashCraft Actions panel data: ActionScript 3.0 API (original work, MIT OR Apache-2.0).
package flash.net {
// Downloads text, binary data or URL-encoded variables from a URL.
class URLLoader extends EventDispatcher {
	var bytesLoaded:uint;
	var bytesTotal:uint;
	// The data received, once loading completes.
	var data:*;
	// Whether data arrives as text, binary or variables.
	var dataFormat:String;
	function URLLoader(request:URLRequest = null);
	function close():void;
	// Starts loading from the request's URL.
	function load(request:URLRequest):void;
	event complete:Event;
	event httpStatus:HTTPStatusEvent;
	event ioError:IOErrorEvent;
	event open:Event;
	event progress:ProgressEvent;
	event securityError:SecurityErrorEvent;
}
// The URL, method, headers and data of an HTTP request.
class URLRequest {
	var contentType:String;
	// Variables or a body to send with the request.
	var data:Object;
	var digest:String;
	// GET or POST.
	var method:String;
	var requestHeaders:Array;
	// The address to request.
	var url:String;
	function URLRequest(url:String = null);
}
// One HTTP request header: a name and a value.
class URLRequestHeader {
	var name:String;
	var value:String;
	function URLRequestHeader(name:String = "", value:String = "");
}
// Values for URLRequest.method.
class URLRequestMethod {
	static const GET:String;
	static const POST:String;
}
// Name/value pairs to send with a URLRequest or received from a URLLoader.
class URLVariables {
	function URLVariables(source:String = null);
	// Parses a URL-encoded string into properties.
	function decode(source:String):void;
	function toString():String;
}
// Values for URLLoader.dataFormat.
class URLLoaderDataFormat {
	static const BINARY:String;
	static const TEXT:String;
	static const VARIABLES:String;
}
// Low-level access to downloading data as it arrives.
class URLStream extends EventDispatcher implements IDataInput {
	var bytesAvailable:uint;
	var connected:Boolean;
	var endian:String;
	var objectEncoding:uint;
	function URLStream();
	function close():void;
	function load(request:URLRequest):void;
	function readBoolean():Boolean;
	function readByte():int;
	function readBytes(bytes:ByteArray, offset:uint = 0, length:uint = 0):void;
	function readDouble():Number;
	function readFloat():Number;
	function readInt():int;
	function readMultiByte(length:uint, charSet:String):String;
	function readObject():*;
	function readShort():int;
	function readUnsignedByte():uint;
	function readUnsignedInt():uint;
	function readUnsignedShort():uint;
	function readUTF():String;
	function readUTFBytes(length:uint):String;
	event complete:Event;
	event httpStatus:HTTPStatusEvent;
	event ioError:IOErrorEvent;
	event open:Event;
	event progress:ProgressEvent;
	event securityError:SecurityErrorEvent;
}
// Data stored on the user's computer between sessions (a local shared object), or shared through a server.
class SharedObject extends EventDispatcher {
	var client:Object;
	// The stored values; set properties on it and call flush().
	var data:Object;
	static var defaultObjectEncoding:uint;
	var fps:Number;
	var objectEncoding:uint;
	var size:uint;
	// Removes all stored data.
	function clear():void;
	function close():void;
	function connect(myConnection:NetConnection, params:String = null):void;
	// Writes the data to disk now.
	function flush(minDiskSpace:int = 0):String;
	// Returns the local shared object of the given name.
	static function getLocal(name:String, localPath:String = null, secure:Boolean = false):SharedObject;
	static function getRemote(name:String, remotePath:String = null, persistence:Object = false, secure:Boolean = false):SharedObject;
	function send(...arguments):void;
	function setDirty(propertyName:String):void;
	function setProperty(propertyName:String, value:Object = null):void;
	event asyncError:AsyncErrorEvent;
	event netStatus:NetStatusEvent;
	event sync:SyncEvent;
}
// A two-way connection to a media server, or a null connection for progressive video.
class NetConnection extends EventDispatcher {
	var client:Object;
	var connected:Boolean;
	var connectedProxyType:String;
	static var defaultObjectEncoding:uint;
	var farID:String;
	var farNonce:String;
	var maxPeerConnections:uint;
	var nearID:String;
	var nearNonce:String;
	var objectEncoding:uint;
	var protocol:String;
	var proxyType:String;
	var unconnectedPeerStreams:Array;
	var uri:String;
	function NetConnection();
	function addHeader(operation:String, mustUnderstand:Boolean = false, param:Object = null):void;
	// Calls a method on the server.
	function call(command:String, responder:Responder, ...arguments):void;
	function close():void;
	// Opens the connection; pass null for progressive download of video files.
	function connect(command:String, ...arguments):void;
	event asyncError:AsyncErrorEvent;
	event ioError:IOErrorEvent;
	event netStatus:NetStatusEvent;
	event securityError:SecurityErrorEvent;
}
// A stream of audio, video and data over a NetConnection.
class NetStream extends EventDispatcher {
	static const CONNECT_TO_FMS:String;
	static const DIRECT_CONNECTIONS:String;
	var audioCodec:uint;
	var bufferLength:Number;
	// Seconds of media to buffer before playback starts.
	var bufferTime:Number;
	var bufferTimeMax:Number;
	var bytesLoaded:uint;
	var bytesTotal:uint;
	var checkPolicyFile:Boolean;
	// The object whose methods receive callbacks such as onMetaData.
	var client:Object;
	var currentFPS:Number;
	var decodedFrames:uint;
	var farID:String;
	var farNonce:String;
	var inBufferSeek:Boolean;
	var info:NetStreamInfo;
	var liveDelay:Number;
	var maxPauseBufferTime:Number;
	var multicastAvailabilitySendToAll:Boolean;
	var multicastAvailabilityUpdatePeriod:Number;
	var multicastFetchPeriod:Number;
	var multicastInfo:NetStreamMulticastInfo;
	var multicastPushNeighborLimit:Number;
	var multicastRelayMarginDuration:Number;
	var multicastWindowDuration:Number;
	var nearNonce:String;
	var objectEncoding:uint;
	var peerStreams:Array;
	var soundTransform:SoundTransform;
	// The playhead position in seconds.
	var time:Number;
	var videoCodec:uint;
	function NetStream(connection:NetConnection, peerID:String = "connectToFMS");
	function appendBytes(bytes:ByteArray):void;
	function appendBytesAction(netStreamAppendBytesAction:String):void;
	function attach(connection:NetConnection):void;
	function attachAudio(microphone:Microphone):void;
	function attachCamera(theCamera:Camera, snapshotMilliseconds:int = -1):void;
	// Stops playback and closes the stream.
	function close():void;
	function onPeerConnect(subscriber:NetStream):Boolean;
	// Pauses playback.
	function pause():void;
	// Starts playing a media file or stream.
	function play(...arguments):void;
	function play2(param:NetStreamPlayOptions):void;
	function publish(name:String = null, type:String = null):void;
	function receiveAudio(flag:Boolean):void;
	function receiveVideo(flag:Boolean):void;
	function receiveVideoFPS(FPS:Number):void;
	// Resumes paused playback.
	function resume():void;
	// Moves the playhead to a time in seconds.
	function seek(offset:Number):void;
	function send(handlerName:String, ...arguments):void;
	function step(frames:int):void;
	// Toggles between pause and play.
	function togglePause():void;
	event asyncError:AsyncErrorEvent;
	event ioError:IOErrorEvent;
	event netStatus:NetStatusEvent;
}
// A binary TCP socket connection.
class Socket extends EventDispatcher implements IDataInput, IDataOutput {
	var bytesAvailable:uint;
	var connected:Boolean;
	var endian:String;
	var objectEncoding:uint;
	var timeout:uint;
	function Socket(host:String = null, port:int = 0);
	function close():void;
	// Opens a connection to a host and port.
	function connect(host:String, port:int):void;
	// Sends the buffered output.
	function flush():void;
	function readBoolean():Boolean;
	function readByte():int;
	function readBytes(bytes:ByteArray, offset:uint = 0, length:uint = 0):void;
	function readDouble():Number;
	function readFloat():Number;
	function readInt():int;
	function readMultiByte(length:uint, charSet:String):String;
	function readObject():*;
	function readShort():int;
	function readUnsignedByte():uint;
	function readUnsignedInt():uint;
	function readUnsignedShort():uint;
	function readUTF():String;
	function readUTFBytes(length:uint):String;
	function writeBoolean(value:Boolean):void;
	function writeByte(value:int):void;
	function writeBytes(bytes:ByteArray, offset:uint = 0, length:uint = 0):void;
	function writeDouble(value:Number):void;
	function writeFloat(value:Number):void;
	function writeInt(value:int):void;
	function writeMultiByte(value:String, charSet:String):void;
	function writeObject(object:*):void;
	function writeShort(value:int):void;
	function writeUnsignedInt(value:uint):void;
	function writeUTF(value:String):void;
	function writeUTFBytes(value:String):void;
	event close:Event;
	event connect:Event;
	event ioError:IOErrorEvent;
	event securityError:SecurityErrorEvent;
	event socketData:ProgressEvent;
}
// A TCP socket that sends and receives zero-terminated XML or text messages.
class XMLSocket extends EventDispatcher {
	var connected:Boolean;
	var timeout:int;
	function XMLSocket(host:String = null, port:int = 0);
	function close():void;
	function connect(host:String, port:int):void;
	// Sends a message, terminated with a zero byte.
	function send(object:*):void;
	event close:Event;
	event connect:Event;
	event data:DataEvent;
	event ioError:IOErrorEvent;
	event securityError:SecurityErrorEvent;
}
// Calls methods between SWF files running on the same computer.
class LocalConnection extends EventDispatcher {
	var client:Object;
	var domain:String;
	function LocalConnection();
	function allowDomain(...domains):void;
	function allowInsecureDomain(...domains):void;
	function close():void;
	// Listens for calls on a named connection.
	function connect(connectionName:String):void;
	// Calls a method on the SWF listening on a named connection.
	function send(connectionName:String, methodName:String, ...arguments):void;
	event asyncError:AsyncErrorEvent;
	event securityError:SecurityErrorEvent;
	event status:StatusEvent;
}
// A file on the user's computer, for upload, download, load and save.
class FileReference extends EventDispatcher {
	var creationDate:Date;
	var creator:String;
	// The file's contents after load().
	var data:ByteArray;
	var modificationDate:Date;
	// The file name.
	var name:String;
	var size:Number;
	var type:String;
	function FileReference();
	// Opens a dialog for the user to choose a file.
	function browse(typeFilter:Array = null):Boolean;
	function cancel():void;
	function download(request:URLRequest, defaultFileName:String = null):void;
	// Reads the chosen file into data.
	function load():void;
	// Opens a dialog to save data to a file.
	function save(data:*, defaultFileName:String = null):void;
	function upload(request:URLRequest, uploadDataFieldName:String = "Filedata", testUpload:Boolean = false):void;
	event cancel:Event;
	event complete:Event;
	event httpResponseStatus:HTTPStatusEvent;
	event httpStatus:HTTPStatusEvent;
	event ioError:IOErrorEvent;
	event open:Event;
	event progress:ProgressEvent;
	event securityError:SecurityErrorEvent;
	event select:Event;
	event uploadCompleteData:DataEvent;
}
// A list of FileReference objects chosen together.
class FileReferenceList extends EventDispatcher {
	var fileList:Array;
	function FileReferenceList();
	function browse(typeFilter:Array = null):Boolean;
	event cancel:Event;
	event select:Event;
}
// A file-type filter for the browse dialog.
class FileFilter {
	var description:String;
	var extension:String;
	var macType:String;
	function FileFilter(description:String, extension:String, macType:String = null);
}
// AMF encoding versions for objectEncoding properties.
class ObjectEncoding {
	static const AMF0:uint;
	static const AMF3:uint;
	static const DEFAULT:uint;
	static var dynamicPropertyWriter:IDynamicPropertyWriter;
}
// Handles the result or failure of a NetConnection.call().
class Responder {
	function Responder(result:Function, status:Function = null);
}
// Options for NetStream.play2() stream switching.
class NetStreamPlayOptions extends EventDispatcher {
	var len:Number;
	var oldStreamName:String;
	var offset:Number;
	var start:Number;
	var streamName:String;
	var transition:String;
	function NetStreamPlayOptions();
}
// Quality-of-service statistics of a NetStream.
class NetStreamInfo {
	var audioBufferByteLength:Number;
	var audioBufferLength:Number;
	var audioByteCount:Number;
	var audioBytesPerSecond:Number;
	var audioLossRate:Number;
	var byteCount:Number;
	var currentBytesPerSecond:Number;
	var dataBufferByteLength:Number;
	var dataBufferLength:Number;
	var dataByteCount:Number;
	var dataBytesPerSecond:Number;
	var droppedFrames:Number;
	var isLive:Boolean;
	var maxBytesPerSecond:Number;
	var metaData:Object;
	var playbackBytesPerSecond:Number;
	var resourceName:String;
	var SRTT:Number;
	var uri:String;
	var videoBufferByteLength:Number;
	var videoBufferLength:Number;
	var videoByteCount:Number;
	var videoBytesPerSecond:Number;
	var videoLossRate:Number;
	var xmpData:Object;
	function toString():String;
}
// A change to a remote shared object's data.
class SyncEvent extends Event {
	static const SYNC:String;
	var changeList:Array;
	function SyncEvent(type:String, bubbles:Boolean = false, cancelable:Boolean = false, changeList:Array = null);
}
// Opens a URL in a browser window.
function navigateToURL(request:URLRequest, window:String = null):void;
// Sends a request to a URL and ignores any response.
function sendToURL(request:URLRequest):void;
// Keeps an object's class when it is encoded in AMF.
function registerClassAlias(aliasName:String, classObject:Class):void;
function getClassByAlias(aliasName:String):Class;
}
