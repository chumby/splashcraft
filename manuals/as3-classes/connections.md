# Stored Data and Connections

More classes of `flash.net`: to keep data on the user's computer, to talk with other movies, and
with servers.

## SharedObject

Keeps data on the user's computer until the next visit, as a web page's cookies do. It never goes
to a server.

```as3
import flash.net.SharedObject;

var saved:SharedObject = SharedObject.getLocal("manual_game");
if (saved.data.score == undefined) saved.data.score = 0;
saved.data.score += 10;
saved.data.names = ["Ann", "Bob"];
trace(saved.data.score, saved.data.names[1]);
saved.clear();
trace(saved.data.score);
```

```text?output
10 Bob
undefined
```

What you put in `data` is stored: numbers, texts, booleans, dates, arrays, XML, `ByteArray`,
vectors and plain objects. Objects of your own classes come back as plain ones, unless the class is
[registered](#objects-as-bytes). Functions and display objects are not stored. Assign to properties
of `data`, never to `data` itself (`ReferenceError` 1074).

| Member | Is |
|---|---|
| `SharedObject.getLocal(name:String, localPath:String = null, secure:Boolean = false):SharedObject` | Opens one, or makes it (static) |
| `data:Object` | The stored properties (read only) |
| `flush(minDiskSpace:int = 0):String` | Writes it now: `SharedObjectFlushStatus.FLUSHED`, or `PENDING` while the user is asked for more room. An `Error` (2130) if it can't |
| `clear():void` | Removes all its data |
| `size:uint` | Its size in bytes (read only) |
| `setProperty(propertyName:String, value:Object = null):void` | Sets a property |
| `objectEncoding:uint` | How it is written; see [below](#objects-as-bytes) |
| `SharedObject.defaultObjectEncoding:uint` | The same for new ones (static) |

- `getLocal()` is an `Error` (2134) if the name is empty or has a space or one of
  `~ % & \ ; : " ' , < > ? #`, if the path isn't part of the movie's address, or if the user
  doesn't allow storage. Be ready to catch it.
- It is also written when the movie ends, but only `flush()` tells whether that worked. The user
  allows a domain 100 KB unless they change it.
- After `PENDING` the event `NetStatusEvent.NET_STATUS` has `info.code`
  `"SharedObject.Flush.Success"` or `"SharedObject.Flush.Failed"`.
- An object belongs to the movie's address. To share one between movies of the same domain, give
  both the same path: `getLocal("game", "/")`. With `secure`, only movies loaded by HTTPS can open
  it.
- The same name gives the same object, as long as it is in use.

Shared with others through a media server:

| Member | Is |
|---|---|
| `SharedObject.getRemote(name:String, remotePath:String = null, persistence:Object = false, secure:Boolean = false):SharedObject` | Opens one on the server (static); `remotePath` is the connection's `uri` |
| `connect(myConnection:NetConnection, params:String = null):void`, `close():void` | Joins it, leaves it |
| `fps:Number` | How often changes are sent (write only) |
| `setDirty(propertyName:String):void` | Marks a property as changed; `setProperty()` does it by itself |
| `send(...arguments):void` | Calls a function in all that are joined: its name, then its arguments |
| `client:Object` | The object whose functions `send()` calls |

`SyncEvent.SYNC` comes when something has changed. SplashCraft's own player has no such connections.

`SharedObject.deleteAll()` and `getDiskUsage()` exist but don't work (2014).

## LocalConnection

Lets movies on the same computer call each other's functions, even in different browsers.

```as3
import flash.net.LocalConnection;

var receiver:LocalConnection = new LocalConnection();
receiver.client = {
  show: function(text:String, count:int):void {
    trace(text, count);
  }
};
receiver.connect("_manual_channel");

var sender:LocalConnection = new LocalConnection();
sender.send("_manual_channel", "show", "Hello", 3);
```

```text?output
Hello 3
```

| Member | Is |
|---|---|
| `new LocalConnection()` | |
| `connect(connectionName:String):void` | Receives calls under this name. An `ArgumentError` (2082) if it is taken, by this one or another |
| `send(connectionName:String, methodName:String, ...arguments):void` | Calls a function of the receiver |
| `close():void` | Stops receiving; an `ArgumentError` (2083) if it doesn't |
| `client:Object` | The object whose functions can be called; at first the connection itself |
| `domain:String` | The domain of this movie, `"localhost"` for a local one (read only) |
| `allowDomain(...domains):void` | Lets movies of these domains call; `"*"` for all |
| `allowInsecureDomain(...domains):void` | The same for HTTP movies that call one loaded by HTTPS |
| `isPerUser:Boolean` | Whether only movies of the same user of a Mac can connect; `false` at first (10) |
| `LocalConnection.isSupported:Boolean` | Whether there is such a thing on the device (static, 10) |

- After `send()` a `StatusEvent.STATUS` comes, whose `level` is `"status"`, or `"error"` if nobody
  receives. Without a listener the latter is reported as an error.
- An error in the called function comes as `AsyncErrorEvent.ASYNC_ERROR` at the receiver.
- For movies of different domains start the name with `_`; other names have the domain put before
  them. A name with `:` is an `ArgumentError` (2004).
- A message can hold up to 40 KB.
- It works both ways only with two connections under two names.

## Socket

A TCP connection to a server, for bytes. It reads and writes with the same methods as a
[ByteArray](bytearray.md):

- `readBoolean()`, `readByte()`, `readUnsignedByte()`, `readShort()`, `readUnsignedShort()`,
  `readInt()`, `readUnsignedInt()`, `readFloat()`, `readDouble()`, `readUTF()`, `readUTFBytes()`,
  `readMultiByte()`, `readBytes()`, `readObject()`
- `writeBoolean()`, `writeByte()`, `writeShort()`, `writeInt()`, `writeUnsignedInt()`, `writeFloat()`,
  `writeDouble()`, `writeUTF()`, `writeUTFBytes()`, `writeMultiByte()`, `writeBytes()`,
  `writeObject()`

```as3
import flash.events.*;
import flash.net.Socket;

var socket:Socket = new Socket();
socket.addEventListener(Event.CONNECT, function(event:Event):void {
  socket.writeUTFBytes("HELLO\r\n");
  socket.flush();
});
socket.addEventListener(ProgressEvent.SOCKET_DATA, function(event:ProgressEvent):void {
  trace(socket.readUTFBytes(socket.bytesAvailable));
});
socket.addEventListener(IOErrorEvent.IO_ERROR, function(event:IOErrorEvent):void {
  trace("No connection");
});
trace(socket.connected, socket.endian, socket.timeout);
```

```text?output
false bigEndian 20000
```

| Member | Is |
|---|---|
| `new Socket(host:String = null, port:int = 0)` | With a host it connects at once |
| `connect(host:String, port:int):void` | Connects; a port that can't be is a `SecurityError` (2003) |
| `close():void` | Ends the connection |
| `flush():void` | Sends what was written |
| `connected:Boolean` | (read only) |
| `bytesAvailable:uint` | How much can be read now (read only) |
| `endian:String`, `objectEncoding:uint` | As in a `ByteArray` |
| `timeout:uint` | How many milliseconds connecting may take, at least 250 (10) |

Without a connection, reading, writing and closing are an `IOError` (2002). Data may arrive in
pieces: collect it until you have a whole message. Events: `Event.CONNECT`,
`ProgressEvent.SOCKET_DATA`, `Event.CLOSE` when the *server* ends it, `IOErrorEvent.IO_ERROR`,
`SecurityErrorEvent.SECURITY_ERROR`.

The server has to allow it, also to movies of its own domain: the player first asks at port 843,
then at the port itself, for a [policy file](system.md#security) with a line such as
`<allow-access-from domain="*" to-ports="7000"/>`.

## XMLSocket

The simpler form, for texts: each message ends with a zero byte.

| Member | Is |
|---|---|
| `new XMLSocket(host:String = null, port:int = 0)` | |
| `connect(host:String, port:int):void`, `close():void` | |
| `send(object:*):void` | Sends the text of anything, such as XML, and a zero byte |
| `connected:Boolean` | (read only) |
| `timeout:int` | As for `Socket` (10) |

Events: `Event.CONNECT`, `DataEvent.DATA`, whose `data` is a message, `Event.CLOSE`, and the two
error events.

## Objects as bytes

`ByteArray.writeObject()`, shared objects, `Socket` and `NetConnection` write objects in a format
called AMF. `ObjectEncoding.AMF3` is the one of ActionScript 3.0, `ObjectEncoding.AMF0` the older
one, `ObjectEncoding.DEFAULT` is AMF3. Another number is an `ArgumentError` (2008).

An object of your class comes back as a plain object, unless its class has a name in the format:

| Function | Does |
|---|---|
| `registerClassAlias(aliasName:String, classObject:Class):void` | Gives a class a name. Do it before writing, and before reading |
| `getClassByAlias(aliasName:String):Class` | The class of a name; a `ReferenceError` (1014) if there is none |

```as3
import flash.geom.Point;
import flash.net.registerClassAlias;
import flash.utils.ByteArray;

registerClassAlias("Point", Point);
var bytes:ByteArray = new ByteArray();
bytes.writeObject(new Point(3, 4));
bytes.position = 0;
var copy:Object = bytes.readObject();
trace(copy is Point, copy.length);
```

```text?output
true 5
```

The class needs a constructor that works without arguments. Public variables, and properties with
both a getter and a setter, are written; not those marked `[Transient]`. A class that implements
[`IExternalizable`](bytearray.md) writes itself.

`ObjectEncoding.dynamicPropertyWriter` can be set to an object that chooses which dynamic properties
are written: it implements `IDynamicPropertyWriter`, whose `writeDynamicProperties(obj:Object,
output:IDynamicPropertyOutput):void` calls `output.writeDynamicProperty(name:String, value:*):void`
for each.
