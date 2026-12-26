# Sound

Plays sounds from the library or from MP3 files, and sets volume and balance.

```as?part
var bell:Sound = new Sound(this);
bell.attachSound("bell");
bell.start();
```

`"bell"` is the linkage identifier of the sound in the library, set with *Export for
ActionScript*.

| Member | Does |
|---|---|
| `new Sound([target:Object])` | For the sounds of a clip. Without a clip, for *all* sounds of the movie |
| `attachSound(id:String)` | Takes a sound from the library |
| `loadSound(url:String, stream:Boolean)` | Loads an MP3 file. With `true` it plays as soon as enough has arrived; with `false` wait for `onLoad` and call `start()` |
| `start([offset:Number], [loops:Number])` | Plays from `offset` seconds on, this many times |
| `stop([id:String])` | Stops the clip's sounds, or the one named |
| `setVolume(value:Number)`, `getVolume():Number` | 0 to 100; 100 at first |
| `setPan(value:Number)`, `getPan():Number` | -100 left to 100 right |
| `setTransform(t:Object)`, `getTransform():Object` | How much of each channel goes to which side; see below |
| `duration:Number`, `position:Number` | Length, and how far it has played, in milliseconds (read only) |
| `getBytesLoaded():Number`, `getBytesTotal():Number` | How much has arrived |
| `id3:Object` | The tags of an MP3 file, such as `id3.songname`, `id3.artist`, `id3.TIT2` |
| `checkPolicyFile:Boolean` | Whether to get another domain's policy file first (player 9) |
| `onLoad(success:Boolean)` | Called when an MP3 has been loaded |
| `onSoundComplete()` | Called when it has played to its end |
| `onID3()` | Called when tags have arrived |

Volume and balance belong to the *clip*: two `Sound` objects for the same clip share them. For
sounds with volumes of their own, give each an empty clip:

```as
var music:Sound = new Sound(createEmptyMovieClip("music_mc", 1));
var effects:Sound = new Sound(createEmptyMovieClip("effects_mc", 2));
music.setVolume(40);
trace(music.getVolume() + " " + effects.getVolume());
```

```text?output
40 100
```

The object for `setTransform()` has `ll` and `lr`, how many percent of the left and the right
channel go to the left speaker, and `rr` and `rl`, the same for the right one:

```as
var s:Sound = new Sound(createEmptyMovieClip("s_mc", 1));
s.setPan(-100);
var t = s.getTransform();
trace(t.ll + " " + t.lr + " " + t.rl + " " + t.rr);
```

```text?output
100 0 0 0
```

- To pause: keep `position`, `stop()`, and later `start(kept / 1000)`.
- A looped MP3 has a short gap, since the format adds silence. Sounds in the library don't.
- Only so many sounds play at a time: 8 in older players, 32 in newer ones.
- `stopAllSounds()` stops everything.
