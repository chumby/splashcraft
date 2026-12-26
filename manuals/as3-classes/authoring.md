# In the Authoring Program

`adobe.utils` is for movies that run inside the program that makes movies: panels, and windows of
JSFL commands and tools. Elsewhere these functions do nothing.

## MMExecute

`MMExecute(script:String):String` runs a JSFL script and gives its result, always as text.

```as3
import adobe.utils.MMExecute;

var count:int = int(MMExecute("fl.getDocumentDOM().selection.length"));
var folder:String = "file:///tools/";
MMExecute("fl.runScript('" + folder + "align.jsfl')");
```

So a panel is a movie whose buttons call `MMExecute()`. SplashCraft shows such movies too: put them
into the *WindowSWF* folder. Text that comes from the user has to be made safe before it goes into a
script: a quotation mark in it ends the string.

`MMEndCommand(endStatus:Boolean, notifyString:String):void` (10) ends a command that shows a movie.

## XMLUI

For a movie in a window that was described in XML:

| Member | Does |
|---|---|
| `XMLUI.getProperty(name:String):String`, `XMLUI.setProperty(name:String, value:String):void` | Reads and sets the window's values (static) |
| `XMLUI.accept():void`, `XMLUI.cancel():void` | Closes it, as OK and Cancel do (static) |

## CustomActions

Descriptions of functions for the Actions panel, as XML:

| Member | Does |
|---|---|
| `CustomActions.actionsList:Array` | The names of those installed (static, read only) |
| `CustomActions.installActions(name:String, data:String):void`, `CustomActions.uninstallActions(name:String):void` | Adds one; takes it out (static) |
| `CustomActions.getActions(name:String):String` | Its text (static) |

## ProductManager

`new ProductManager(name:String = null, shared:Boolean = false)` starts and installs programs that
belong to the player, such as AIR. Only movies of the maker may use it. It has `installed:Boolean`,
`installedVersion:String` and `running:Boolean` (read only), `launch(parameters:String = null):Boolean`,
`download(caption:String = null, fileName:String = null, pathElements:Array = null):Boolean` and
`doSelfUpgrade(os:String):Boolean`.
