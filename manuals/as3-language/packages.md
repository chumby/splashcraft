# Packages and files

## Packages

A package is a named group of definitions, so that two `Button` classes don't get in each other's
way. The name is made of parts with dots between, by custom starting with an address you own,
turned round: `com.example.games`.

```as3?file=com/example/games/Dice.as
package com.example.games {
  public class Dice {
    public var sides:int = 6;
  }
}
```

`package` without a name is the *top-level* package, whose definitions can be used everywhere
without an import. It suits small projects.

Packages don't nest. `com.example.games` isn't a part of `com.example`, and `internal` members of
the one can't be used in the other.

## Files and folders

- Each file holds one definition that others can use: a class, an interface, a function, a
  variable, a constant or a namespace.
- The file has its name: `Dice.as`.
- The folders are the package's parts: `com/example/games/Dice.as`.
- The first folder is in the *source path*: the document's own folder, and those listed in Publish
  Settings under ActionScript 3.0 Settings and in Preferences.

If name and place don't agree, the compiler says so:

```as3?file=com/example/Card.as&error
package com.example.games {
  public class Card {
  }
}
```

```text?output
5001: The name of package 'com.example.games' does not reflect the location of this file. Please change the package definition's name inside this file, or move the file. /src/com/example/Card.as
```

A library (`.swc`) holds compiled classes. The ones used from it are put in the movie as though
they came from files.

## import

A class has to be imported to be used outside its package:

```as3
import com.example.games.Dice;

trace(new Dice().sides);
```

```text?output
6
```

- `import com.example.games.*;` imports all of the package, but none of `com.example.games.cards`.
- An import puts nothing in the movie. Only what the code uses is compiled in.
- Imports go in the package block, before the class, or at the start of a frame script. Each file
  has its own.
- Even with the full name written out, the import is needed.
- Classes of the same package, the top-level package and the language's own (`String`, `Array`,
  `Math`, `Error`, `XML`...) need none.
- The player's classes (`flash.display.Sprite`...) need an import in a class file. In a frame
  script they don't.

Forgetting one is the commonest reason for these two messages:

```as3?file=NoImport.as&error
package {
  public class NoImport {
    private var picture:Sprite;
  }
}
```

```text?output
1046: Type was not found or was not a compile-time constant: Sprite.
```

```as3?error
trace(new Dice());
```

```text?output
1180: Call to a possibly undefined method Dice.
```

If two imported packages have a class of the same name, write the full name: `new pa.Button()`.

## Functions in packages

A function needn't be in a class. In a package it stands in a file with its name:

```as3?file=com/example/text/quote.as
package com.example.text {
  public function quote(s:String):String {
    return "<" + s + ">";
  }
}
```

```as3
import com.example.text.quote;

trace(quote("hello"));
```

```text?output
<hello>
```

A `var` or `const` can stand in a package in the same way. (The legacy compiler makes code that
the player rejects, with error 1026, of `++` and `--` on such a variable; `+= 1` works in both.)

```as3?file=com/example/text/lines.as
package com.example.text {
  public var lines:int = 3;
}
```

```as3
import com.example.text.lines;

lines += 1;
trace(lines);
trace(lines++ + " " + ++lines + " " + lines--);
trace(lines);
```

```text?output
4
4 6 6
5
```

## Helpers outside the package

After the package block a file can have further classes, functions and variables, which only this
file can use:

```as3?file=Deck.as
package {
  public class Deck {
    private var cards:Array = [new Card("ace"), new Card("king")];

    public function get top():String {
      return cards[0].face;
    }
  }
}

class Card {
  public var face:String;

  public function Card(face:String) {
    this.face = face;
  }
}
```

```as3
trace(new Deck().top);
```

```text?output
ace
```

They have no access attribute, and need imports of their own, after the package block. Loose
statements there run once, before the file's class is first used.

## Definitions of several movies

A loaded movie has its own copy of the classes it was compiled with. Whether it uses those or the
ones of the movie that loads it depends on the *application domain* it is loaded into. A name the
domain above already has always wins over the loaded movie's. See `ApplicationDomain` in the
classes manual.
