# The manuals

Reference manuals for the languages SplashCraft uses, written for it from scratch. They are
original text: facts come from what the compilers and players do, never wording from other
manuals.

| Folder | Manual | State |
|---|---|---|
| `as2-language/` | ActionScript 2.0 Language Reference | first version |
| `as3-language/` | ActionScript 3.0 Language Reference | first version |
| `as2-classes/` | ActionScript 2.0 Classes and Functions | first version |
| `as3-classes/` | ActionScript 3.0 Classes and Functions | all of player 10.2 |
| `jsfl/` | JSFL: Scripts for the Authoring Program | every member the script engine has |
| `avm1/` | AVM1 Bytecode | every action the assembler knows |
| `avm2/` | AVM2 Bytecode | every instruction the assembler knows |

## Pages

A manual is a folder of Markdown pages, one for each chapter, in the order `index.md` lists them.
A page starts with one `#` heading. Links to other pages are relative (`types.md#numbers`). The
Markdown used is what the app's help window draws: headings, paragraphs, emphasis, code, lists,
quotes, tables, rules and links.

In the text, "the player" is any player of SWF movies, and "legacy" the original authoring tool.

## Examples

`cargo test -p ide-player --test manual_examples` compiles every example, plays those with an
output block and compares what they trace. What a code block is follows its fence, after a `?`,
several marks joined with `&`:

| Fence | The block is |
|---|---|
| `as` | A frame's script in ActionScript 2.0 for SWF 8; it has to compile |
| `as?v=6` | The same for another SWF version |
| `as?as1` | The same in ActionScript 1.0 |
| `as?button`, `as?clip` | The script of a button or movie clip instance |
| `as?file=shapes/Circle.as` | A class file, which the page's later examples can use |
| `as?include&file=tools.as` | A file for `#include` in later examples |
| `as?error` | Code that must not compile; an output block after it holds the first message |
| `as?part` | Only shown, not compiled |
| `text?output` | What the block before it traces |

The same command checks that `as2-classes/` has every class, function and property the ActionScript
2.0 compiler declares. A member has to be named in code style on a page with a heading for its
class, or in `rare.md`. For `as3-classes/` it does the same with all that player
10.2 has.

ActionScript 3.0 blocks begin with `as3` and take `v=`, `file=`, `include&file=`, `error` and
`part` in the same way. They are compiled in strict mode for player 10.2 (SWF 11). Besides:

| Fence | The block is |
|---|---|
| `as3?file=Main.as` with an output block | Played as the document class |
| `as3?loose` | Compiled with strict mode off |
| `as3?transitions` | An example of `fl.transitions`, left out where those classes aren't |
| `as3?warning` | Code that compiles with a warning; an output block after it holds the first one |

In `avm1/`, blocks marked `avm1` are listings of bytecode: whole ones (`.doaction` ... `.end`), or only
the actions of frame 1. They are assembled for SWF 8, or for the version in `v=`, and played. `error` and
`part` are as above. The command also checks that every action is in the table of `instructions.md` and
explained in another chapter.

In `avm2/`, blocks marked `avm2` are the same for the other machine: whole ones (`.abc` ... `.endabc`), or only
the instructions of a script's start.

Messages of the ActionScript 3.0 compiler are written with their number: `1067: Implicit ...`.

`cargo test -p ide-jsfl --test manual_examples` does the same for `jsfl/`, in SplashCraft's own script
engine:

| Fence | The block is |
|---|---|
| `jsfl` | A script, run with one new document open; what it traces is in the `text?output` block after it |
| `jsfl?empty` | The same with no document open |
| `jsfl?part` | Only shown |

`file:///work/` is a folder that is empty before each example.

## On the web

`cargo run -p manuals -- FOLDER` makes web pages of all the manuals, with a search over them:
`FOLDER/index.html` opens in a browser as it is. The project's site gets them in the same way.
