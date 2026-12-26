# Loading Data

Classes in `flash.net` that fetch data from a server or a disk. To load movies and pictures, see
[Loader](loader.md); for sound, [Sound](sound.md).

All loading happens while the movie goes on: the call returns at once, and events tell what
becomes of it. A script doesn't have the data in the line after `load()`.

## URLLoader

Loads a whole file.

```as3
import flash.events.*;
import flash.net.*;

var loader:URLLoader = new URLLoader();
loader.addEventListener(Event.COMPLETE, onLoaded);
loader.addEventListener(IOErrorEvent.IO_ERROR, onFault);
loader.addEventListener(SecurityErrorEvent.SECURITY_ERROR, onFault);
loader.load(new URLRequest("page.xml"));

function onLoaded(event:Event):void {
  var page:XML = new XML(event.target.data);
  trace(page.title);
}

function onFault(event:ErrorEvent):void {
  trace("Not loaded: " + event.text);
}
```

| Member | Is |
|---|---|
| `new URLLoader(request:URLRequest = null)` | With a request it starts at once |
| `load(request:URLRequest):void` | Loads; one that was under way is given up |
| `close():void` | Stops loading. An `IOError` (2029) if nothing was ever loaded |
| `dataFormat:String` | What `data` will be; one of `URLLoaderDataFormat` |
| `data:*` | What came: there at `Event.COMPLETE` |
| `bytesLoaded:uint`, `bytesTotal:uint` | How much has arrived; `bytesTotal` is 0 if the server didn't say |

| `URLLoaderDataFormat` | `data` is |
|---|---|
| `TEXT` (`"text"`), at first | A `String`, read as UTF-8 |
| `BINARY` (`"binary"`) | A [`ByteArray`](bytearray.md) |
| `VARIABLES` (`"variables"`) | A `URLVariables` |

Events: `Event.OPEN`, `ProgressEvent.PROGRESS`, `HTTPStatusEvent.HTTP_STATUS`, then
`Event.COMPLETE`; or `IOErrorEvent.IO_ERROR` or `SecurityErrorEvent.SECURITY_ERROR`. A fault that
nothing listens to is traced by debug players. A server's answer such as 404 is an `ioError`.

## URLRequest

What to load, and how. `load()` methods all over the player take one.

| Member | Is |
|---|---|
| `new URLRequest(url:String = null)` | |
| `url:String` | The address; one that isn't complete counts from the movie's own |
| `method:String` | `URLRequestMethod.GET` (at first) or `POST`; others are an `ArgumentError` (2008) |
| `data:Object` | What to send: `URLVariables`, a `String` or a `ByteArray` |
| `contentType:String` | For `POST`; `null` at first, which sends `"application/x-www-form-urlencoded"` |
| `requestHeaders:Array` | HTTP headers, as `URLRequestHeader` objects |
| `digest:String` | For library files that the player keeps: their SHA-256 sum in 64 hexadecimal digits; anything else is an `ArgumentError` (2034) |

With `GET`, `data` is put behind the address. A `POST` without data is sent as a `GET`.

`new URLRequestHeader(name:String = "", value:String = "")` has `name` and `value`:

```as3
import flash.net.*;

var request:URLRequest = new URLRequest("http://example.com/save");
request.method = URLRequestMethod.POST;
request.contentType = "application/json";
request.data = "{\"score\": 5}";
request.requestHeaders = [new URLRequestHeader("X-Game", "chess")];
```

Many headers belong to the browser, and loading with them is an `ArgumentError` (2096): `Cookie`,
`Referer`, `User-Agent`, `Host`, `Content-Length`, `Range`, `Origin`, all that begin with `Proxy-`,
and others. `Authorization`, `Accept`, `Content-Type`, `Cache-Control` and those of your own are
allowed; another domain has to agree to them in its [policy file](system.md#security).

`URLRequestMethod` also has `PUT`, `DELETE`, `HEAD` and `OPTIONS`, for desktop applications only.

## URLVariables

Pairs of names and values, as web forms send them. The class is dynamic; the values that come are
strings, and an array if a name occurs more than once.

```as3
import flash.net.URLVariables;

var got:URLVariables = new URLVariables("title=Tea+time&count=3&tag=a&tag=b");
trace(got.title, Number(got.count) + 1, got.tag.length);

var out:URLVariables = new URLVariables();
out.name = "Ann & Bob";
trace(out);
```

```text?output
Tea time 4 2
name=Ann%20%26%20Bob
```

| Member | Does |
|---|---|
| `new URLVariables(source:String = null)` | |
| `decode(source:String):void` | Adds the pairs of a text. A piece without `=`, also an empty one at the end, is an `Error` (2101) |
| `toString():String` | The pairs as text; their order isn't settled |

To send a form:

```as3
import flash.events.Event;
import flash.net.*;

var form:URLVariables = new URLVariables();
form.name = "Ann";
form.score = 120;

var request:URLRequest = new URLRequest("http://example.com/scores");
request.method = URLRequestMethod.POST;
request.data = form;

var sender:URLLoader = new URLLoader();
sender.dataFormat = URLLoaderDataFormat.VARIABLES;
sender.addEventListener(Event.COMPLETE, function(event:Event):void {
  trace(sender.data.answer);
});
```

## URLStream

Reads a file while it arrives. It has the reading methods of [ByteArray](bytearray.md)
(`IDataInput`): `readByte()`, `readUTFBytes()`, `readObject()`...

| Member | Is |
|---|---|
| `new URLStream()` | |
| `load(request:URLRequest):void`, `close():void` | |
| `connected:Boolean` | Whether something was loaded and not closed (read only) |
| `bytesAvailable:uint` | How many bytes can be read now (read only) |
| `endian:String`, `objectEncoding:uint` | As in a `ByteArray` |

The events are those of `URLLoader`. Read in the handler of `ProgressEvent.PROGRESS`, and only as
much as `bytesAvailable`; more is an `EOFError` (2030). Without an open stream reading is an
`IOError` (2029).

## Functions

| Function | Does |
|---|---|
| `navigateToURL(request:URLRequest, window:String = null):void` | Opens an address in the browser: `"_self"`, `"_blank"` (if not given), `"_parent"`, `"_top"` or the name of a window. `"mailto:"` works, too |
| `sendToURL(request:URLRequest):void` | Sends something to a server, without waiting for an answer |

Browsers let `navigateToURL()` open windows only in the handler of a click.

## Fresh copies

Browsers keep files. To get a fresh one from a server, add something that changes to the address:
`"news.txt?t=" + new Date().time`.

## FileReference

Lets the *user* choose a file on their disk, to send it to a server, or (from player 10) to read
it in the movie; or save one.

```as3
import flash.events.*;
import flash.net.*;

var file:FileReference = new FileReference();
file.addEventListener(Event.SELECT, function(event:Event):void {
  file.load();
});
file.addEventListener(Event.COMPLETE, function(event:Event):void {
  trace(file.name, file.size);
  trace(file.data.readUTFBytes(file.data.length));
});

stage.addEventListener(MouseEvent.CLICK, function(event:MouseEvent):void {
  file.browse([new FileFilter("Texts", "*.txt;*.csv")]);
});
```

| Member | Does |
|---|---|
| `browse(typeFilter:Array = null):Boolean` | Shows the dialog to choose a file |
| `load():void` | Reads the chosen file into `data` (10) |
| `save(data:*, defaultFileName:String = null):void` | Shows the dialog to save; `data` is a `ByteArray`, XML, or else its text (10) |
| `upload(request:URLRequest, uploadDataFieldName:String = "Filedata", testUpload:Boolean = false):void` | Sends the chosen file to a server, as a form in a browser would; up to 100 MB |
| `download(request:URLRequest, defaultFileName:String = null):void` | Saves a file from a server, after a dialog |
| `cancel():void` | Stops sending or saving |
| `name:String` | The file's name, without its folder (read only, as all below) |
| `size:Number`, `type:String` | Its size in bytes; its ending, as `".txt"` |
| `creationDate:Date`, `modificationDate:Date` | |
| `data:ByteArray` | What `load()` has read (10) |
| `creator:String` | Its creator on old Macs |

- From player 10 on `browse()`, `save()` and `download()` work only in the handler of a click or
  key; elsewhere they are an `Error` (2176).
- Only one dialog can be open: `IllegalOperationError` (2041, or 2174 for the same file).
- While no file is chosen, reading the properties is an `IllegalOperationError` (2037).
- Names with `/`, `\`, `:`, `*`, `?`, `"`, `<`, `>`, `|` or `%` can't be saved.

Events: `Event.SELECT` or `Event.CANCEL` after a dialog, then `Event.OPEN`,
`ProgressEvent.PROGRESS`, `Event.COMPLETE`; for sending also `HTTPStatusEvent.HTTP_STATUS` and
`DataEvent.UPLOAD_COMPLETE_DATA`, whose `data` is the server's answer; or `IO_ERROR` or
`SECURITY_ERROR`.

`new FileFilter(description:String, extension:String, macType:String = null)`: `description` is what
the dialog shows, `extension` lists the endings, as `"*.jpg;*.png"`, and `macType` names old Macs'
file types. They are its properties, too.

`FileReferenceList` lets the user choose several files at once: `browse(typeFilter:Array =
null):Boolean`, and after `Event.SELECT` the array `fileList` of `FileReference` objects.
