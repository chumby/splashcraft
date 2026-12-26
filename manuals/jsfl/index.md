# JSFL: Scripts for the Authoring Program

JSFL is JavaScript that works the program itself: it opens documents, draws, changes symbols and
frames, publishes. A script can do in a second what takes an afternoon by hand, such as giving a
hundred clips their linkage names.

Don't confuse it with ActionScript, which runs in the finished movie. JSFL runs while you make it.

## Chapters

1. [Scripts](scripts.md): writing, running and keeping them; errors
2. [The Program](fl.md): `fl`, with its documents, settings and events
3. [Files and Folders](files.md): `FLfile`
4. [Talking to the User](dialogs.md): questions, the Output panel, windows of your own
5. [Documents](document.md): the stage, scenes, versions, data kept in a file
6. [Drawing and Selecting](drawing.md): shapes and text on the stage, and what is done with the selection
7. [The Library](library.md): items, folders, linkage, symbols
8. [Timelines](timeline.md): layers, frames and keyframes
9. [Elements](elements.md): instances, components, shapes and what they are made of
10. [Text](text.md): fields and their letters
11. [Fills, Strokes and Filters](styles.md): how things look
12. [Motion](motion.md): classic, shape and motion tweens, presets, space
13. [Publishing](publishing.md): movies, pictures, profiles
14. [Panels](panels.md): the Actions panel, and panels that are movies
15. [Tools of Your Own](tools.md): scripts as tools
16. [SplashCraft's Additions](additions.md): calls the legacy program doesn't have

## How to read it

Members are listed as they are written in a script. Arguments in brackets can be left out:
`fl.closeAll([ask])`. *Read only* properties can't be set.

"Legacy" is the program JSFL comes from, up to its version 5.5. SplashCraft runs the same scripts,
has some calls more, and does some things right that went wrong there. Where a script would notice,
the text says so.
