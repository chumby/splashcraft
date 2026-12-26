# Stored data and connections

## SharedObject

Keeps data on the user's computer until the next visit, as a web page's cookies do. It never goes
to a server.

```as
var saved:SharedObject = SharedObject.getLocal("game");
if (saved.data.score == undefined) saved.data.score = 0;
saved.data.score += 10;
saved.data.names = ["Ann", "Bob"];
saved.flush();
trace(saved.data.score + " " + saved.data.names[1]);
```

```text?output
10 Bob
```

What you put in `data` is stored: numbers, texts, booleans, dates, arrays and plain objects.
Functions and clips are not. Assign to properties of `data`, never to `data` itself.

| Member | Is |
|---|---|
| `SharedObject.getLocal(name:String, [path:String], [secure:Boolean]):SharedObject` | Opens one, or makes it (static). `null` if the name has a space or a sign such as `~ % & \ ; : " ' , < > ? #` |
| `data:Object` | The stored properties |
| `flush([minimum:Number]):Object` | Writes it now: `true`, `false` if it can't, or `"pending"` while the user is asked for more room |
| `clear()` | Removes all its data |
| `getSize():Number` | Its size in bytes |
| `onStatus(info:Object)` | Called after `"pending"` with `"SharedObject.Flush.Success"` or `"SharedObject.Flush.Failed"` |

It is also written when the movie ends, but only `flush()` tells whether that worked. The user
allows a domain 100 KB unless they change it.

An object belongs to the movie's address. To share one between movies of the same domain, give both
the same path: `getLocal("game", "/")`. With `secure`, only movies loaded by HTTPS can open it.

Shared with others through a media server:

| Member | Is |
|---|---|
| `SharedObject.getRemote(name:String, uri:String, [persistent:Object], [secure:Boolean]):SharedObject` | Opens one on the server (static) |
| `connect(connection:NetConnection):Boolean`, `close()` | Joins it, leaves it |
| `setFps(updates:Number):Boolean` | How often changes are sent |
| `send(handler:String, [argument...])` | Calls a function in all that are joined |
| `onSync(changes:Array)` | Called when something has changed; each entry has `code` and `name` |

## LocalConnection

Lets movies on the same computer call each other's functions, even in different browsers.

```as
var receiver:LocalConnection = new LocalConnection();
receiver.show = function(text:String, count:Number) {
  trace(text + " " + count);
};
trace(receiver.connect("my_channel"));

var sender:LocalConnection = new LocalConnection();
sender.send("my_channel", "show", "Hello", 3);
```

```text?output
true
Hello 3
```

| Member | Is |
|---|---|
| `new LocalConnection()` | |
| `connect(name:String):Boolean` | Receives calls under this name; `false` if it is taken |
| `send(name:String, method:String, [argument...]):Boolean` | Calls a function of the receiver. `false` only if the call itself is wrong |
| `close()` | Stops receiving |
| `domain():String` | The domain of this movie, `"localhost"` for a local one |
| `allowDomain(domain:String):Boolean` | A function you assign: `true` lets a movie of that domain call |
| `allowInsecureDomain(domain:String):Boolean` | The same for HTTP movies that call one loaded by HTTPS |
| `onStatus(info:Object)` | Called after `send()`: `info.level` is `"status"`, or `"error"` if nobody receives |

- Only movies from the same domain can connect, unless `allowDomain` lets them.
- For movies of different domains start the name with `_`; other names have the domain put
  before them.
- A message can hold up to 40 KB. The names of the class's own methods can't be called.
- It works both ways only with two connections under two names.
