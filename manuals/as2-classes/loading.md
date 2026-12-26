# Loading

All loading happens while the movie goes on: the call returns at once, and a handler is called
later. Set the handler *before* loading. The functions `loadMovie()` and `loadVariables()` are
older forms that don't tell when they are done.

A movie can load from its own domain. From another, data is only allowed if that server has a
policy file; see [System.security](system.md#systemsecurity). Movies on the user's disk may read
either local files or the network, as chosen in Publish Settings.

## MovieClipLoader

Loads movies and pictures (JPEG; from player 8 GIF and PNG) into a clip or level, and reports.

```as?part
var holder:MovieClip = createEmptyMovieClip("holder", getNextHighestDepth());
var loader:MovieClipLoader = new MovieClipLoader();
var listener = new Object();
listener.onLoadProgress = function(target, loaded, total) {
  trace(Math.round(loaded / total * 100) + "%");
};
listener.onLoadInit = function(target) {
  target._x = (Stage.width - target._width) / 2;
};
listener.onLoadError = function(target, code) {
  trace("Failed: " + code);
};
loader.addListener(listener);
loader.loadClip("picture.jpg", holder);
```

| Member | Does |
|---|---|
| `new MovieClipLoader()` | One can load any number of things |
| `loadClip(url:String, target:Object):Boolean` | Starts loading into a clip, its path, or a level's number |
| `unloadClip(target:Object):Boolean` | Takes it out again, or stops the loading |
| `getProgress(target:Object):Object` | An object with `bytesLoaded` and `bytesTotal` |
| `addListener(listener:Object):Boolean`, `removeListener(listener:Object):Boolean` | [Listeners](listeners.md) |
| `checkPolicyFile:Boolean` | Whether to get the other domain's policy file first, needed if a script is to read a picture's pixels (player 9) |

The events, in the order they come:

| Event | |
|---|---|
| `onLoadStart(target:MovieClip)` | Loading has begun |
| `onLoadProgress(target:MovieClip, loaded:Number, total:Number)` | More has arrived |
| `onLoadComplete(target:MovieClip, status:Number)` | All has arrived; its scripts haven't run |
| `onLoadInit(target:MovieClip)` | Its first frame has run: only now are its size, clips and variables there |
| `onLoadError(target:MovieClip, code:String, status:Number)` | Instead of these: `"URLNotFound"` or `"LoadNeverCompleted"` |

`status` is the server's HTTP code, 0 if unknown (player 8).

Loading replaces what is in the target, including handlers and variables set on it.

## LoadVars

Exchanges `name=value` pairs with a server, or reads any text. The values become properties of
the object, always as strings.

```as?part
var data:LoadVars = new LoadVars();
data.onLoad = function(success:Boolean) {
  if (success) trace(this.title);
  else trace("Not loaded");
};
data.load("page.txt");
```

The file, in UTF-8, looks like `title=Tea+time&count=3`. Special characters are written as `%`
codes.

| Member | Does |
|---|---|
| `new LoadVars()` | |
| `load(url:String):Boolean` | Loads pairs |
| `sendAndLoad(url:String, target:Object, [method:String]):Boolean` | Sends the object's variables, and loads the answer into another `LoadVars` or `XML`. `"POST"` if not given |
| `send(url:String, [window:String], [method:String]):Boolean` | Sends them; the answer goes to a browser window |
| `decode(text:String)` | Reads pairs from a text |
| `toString():String` | The object's variables as pairs |
| `getBytesLoaded():Number`, `getBytesTotal():Number` | How much has arrived |
| `loaded:Boolean` | Whether the last loading has ended well |
| `contentType:String` | `"application/x-www-form-urlencoded"` at first |
| `addRequestHeader(name:Object, value:String)` | Adds an HTTP header for `POST`; also takes an array of names and values |
| `onLoad(success:Boolean)` | Called when all has been read |
| `onData(text:String)` | Called before that with the raw text, or `undefined` if it failed |
| `onHTTPStatus(status:Number)` | Called with the HTTP code (player 8) |

```as
var v:LoadVars = new LoadVars();
v.decode("title=Tea+time&count=3");
trace(v.title + " " + (Number(v.count) + 1));

var out:LoadVars = new LoadVars();
out.name = "Ann & Bob";
trace(out);
```

```text?output
Tea time 4
name=Ann%20%26%20Bob
```

To read a plain text file, replace `onData`; then nothing is taken apart and `onLoad` isn't
called:

```as
var file:LoadVars = new LoadVars();
file.onData = function(text:String) {
  if (text == undefined) trace("not found");
  else trace(text);
};
file.load("story.txt");
```

Browsers keep copies of files. To get a fresh one from a server, add something that changes:
`"news.txt?t=" + new Date().getTime()`.
