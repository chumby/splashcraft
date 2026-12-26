# Files, printing and the page

## FileReference

`flash.net.FileReference`, from player 8: lets the user pick a file to send to a server, or save
one from there. The movie never sees the file's contents or its folder.

```as?part
import flash.net.FileReference;

var file:FileReference = new FileReference();
var listener = new Object();
listener.onSelect = function(file:FileReference) {
  trace(file.name + ", " + file.size + " bytes");
  file.upload("http://www.example.com/upload.php");
};
listener.onProgress = function(file:FileReference, sent:Number, total:Number) {
  trace(Math.round(sent / total * 100) + "%");
};
listener.onComplete = function(file:FileReference) {
  trace("Done");
};
file.addListener(listener);
choose_btn.onRelease = function() {
  file.browse([{description: "Pictures", extension: "*.jpg;*.png"}]);
};
```

| Member | Is |
|---|---|
| `new FileReference()` | Keep it in a variable of the timeline, or it may vanish while working |
| `browse([types:Array]):Boolean` | Opens the dialog. Each type has `description`, `extension` and, for old Macs, `macType` |
| `upload(url:String, [fieldName:String], [test:Boolean]):Boolean` | Sends the file as a form with `POST`; the field is `"Filedata"` if not given |
| `download(url:String, [fileName:String]):Boolean` | Asks where to save, and loads a file there |
| `cancel()` | Stops |
| `name:String`, `size:Number`, `type:String` | The file chosen (read only); `type` is its extension |
| `creationDate:Date`, `modificationDate:Date`, `creator:String` | More about it; `creator` for old Macs (read only) |
| `postData:String` | Variables to send along (player 9) |
| `addListener(listener:Object)`, `removeListener(listener:Object):Boolean` | [Listeners](listeners.md) |

| Event | |
|---|---|
| `onSelect(file)`, `onCancel(file)` | The user has chosen, or not |
| `onOpen(file)` | The transfer begins |
| `onProgress(file, done, total)` | It goes on |
| `onComplete(file)` | It has ended well |
| `onUploadCompleteData(file, answer)` | The server has answered (player 9) |
| `onHTTPError(file, status)`, `onIOError(file)`, `onSecurityError(file, text)` | It has failed |

From player 10, `browse()` and `download()` work only in answer to a click or key. The player is
made for files up to 100 MB.

## FileReferenceList

`flash.net.FileReferenceList`: the same for several files at once.

| Member | Is |
|---|---|
| `new FileReferenceList()` | |
| `browse([types:Array]):Boolean` | Opens the dialog |
| `fileList:Array` | The files chosen, each a `FileReference` to upload by itself |
| `addListener(listener:Object)`, `removeListener(listener:Object):Boolean` | [Listeners](listeners.md) with `onSelect` and `onCancel` |

## PrintJob

```as?part
var job:PrintJob = new PrintJob();
if (job.start()) {
  var pages = 0;
  if (job.addPage("page1_mc")) pages++;
  if (job.addPage("page2_mc", {xMin: 0, xMax: 400, yMin: 0, yMax: 600})) pages++;
  if (pages > 0) job.send();
}
delete job;
```

| Member | Is |
|---|---|
| `new PrintJob()` | One for each printing |
| `start():Boolean` | Opens the print dialog; `false` if the user cancels |
| `addPage(target:Object, [area:Object], [options:Object], [frame:Number]):Boolean` | Adds a clip, or a level by number, as a page. The options can be `{printAsBitmap: true}` |
| `send()` | Prints |
| `paperWidth:Number`, `paperHeight:Number` | The paper in points, 72 to an inch; set after `start()` (read only) |
| `pageWidth:Number`, `pageHeight:Number` | The part that can be printed (read only) |
| `orientation:String` | `"portrait"` or `"landscape"` (read only) |

A pixel is printed as one point. The player doesn't fit anything to the paper: scale the clip
first. Do it all in one script without waiting. `printAsBitmap` is needed for transparency, but
makes text coarser.

## ExternalInterface

`flash.external.ExternalInterface`, from player 8: calls between the movie and the page or program
it is in. All members are static.

| Member | Is |
|---|---|
| `ExternalInterface.available:Boolean` | Whether it works here |
| `ExternalInterface.call(method:String, [argument...]):Object` | Calls a function in the page and gives its result; `null` if it can't |
| `ExternalInterface.addCallback(name:String, instance:Object, method:Function):Boolean` | Lets the page call a function; `instance` becomes `this` |

```as
import flash.external.ExternalInterface;

function setTitle(text:String):String {
  title_txt.text = text;
  return "ok";
}
if (ExternalInterface.available) {
  ExternalInterface.addCallback("setTitle", this, setTitle);
  ExternalInterface.call("movieReady");
} else {
  trace("not in a page");
}
```

```text?output
not in a page
```

In the page, the function belongs to the movie's element:
`document.getElementById("movie").setTitle("Hello")`. Numbers, texts, booleans, arrays and plain
objects can be passed. The page's parameter `allowScriptAccess` must permit it: `"sameDomain"`,
`"always"` or `"never"`.
