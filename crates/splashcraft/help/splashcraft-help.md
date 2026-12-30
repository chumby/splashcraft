# SplashCraft Help

SplashCraft is an authoring tool for SWF animations that reads and writes legacy 5.5 FLA
documents. It works on its own out of the box, and it can also reuse the configuration
files of a legacy 5.5 installation you own: components, common libraries, templates, motion
presets, HTML templates, SWCs and more. This guide says what goes where.

Use **Sections ▼** above to jump to a topic.

## The settings folder

SplashCraft keeps its settings, and looks for the legacy files, in one folder:

| System | Settings folder |
|---|---|
| Linux | `~/.config/splashcraft` (or `$XDG_CONFIG_HOME/splashcraft`) |
| macOS | `~/Library/Application Support/SplashCraft` |
| Windows | `%APPDATA%\SplashCraft` |
| Linux, snap | `~/snap/splashcraft/current/.config/splashcraft` |
| Linux, Flatpak | `~/.var/app/com.blueocty.SplashCraft/config/splashcraft` |

SplashCraft's Help window shows the path on this computer at its top. The browser version of
SplashCraft has no settings folder: it uses its built-in defaults, and keeps **Edit >
Preferences** in the browser. A browser gives no fonts: text shows in a substitute until you drop
the font files (`.ttf`, `.otf`) on the window.

In the browser, SplashCraft's keyboard shortcuts are its own: Ctrl+D duplicates without the
browser bookmarking the page, F5 inserts a frame without reloading it, Ctrl+1 to Ctrl+8 zoom
without switching tabs. Keys SplashCraft gives no command keep the browser's meaning. A few the
browser always keeps for itself: use the menus for **New** (Ctrl+N), **Close** (Ctrl+W) and
the others browsers reserve (Ctrl+T, Ctrl+Shift+N, Ctrl+Shift+T, Ctrl+Shift+W).

An empty settings folder is fine. Everything below is optional: when a folder is missing,
SplashCraft uses its own built-in version or leaves that feature empty (see
[What is built in](#what-is-built-in)).

## Reusing legacy 5.5's files

The legacy 5.5 keeps its configuration in two places. The shared one holds most files:

- macOS: `/Applications/Adobe Flash CS5.5/Common/Configuration`
- Windows: `C:\Program Files\Adobe\Adobe Flash CS5.5\Common\Configuration`

and a per-user one holds what you changed or added (commands, custom presets, snippets):

- macOS: `~/Library/Application Support/Adobe/Flash CS5.5/<language>/Configuration`
- Windows: `%LOCALAPPDATA%\Adobe\Flash CS5.5\<language>\Configuration`

To reuse something, copy the folder of the same name into SplashCraft's settings folder. For
example, the legacy `Configuration/Templates` becomes `<settings folder>/Templates`. When a
folder exists in both places, copy the shared one first, then the per-user one over it.

> The legacy files belong to its vendor. SplashCraft doesn't include them; copy them only
> from a legacy 5.5 installation you are licensed to use.

### At a glance

| Folder in the settings folder | Used for | From the legacy `Configuration` |
|---|---|---|
| `ActionScript 3.0/` | AS3 compiling: playerglobal, libraries, RSLs | `ActionScript 3.0` |
| `Classes/` | AS2 global class path (the `mx` classes) | `Classes` |
| `Components/` | Components panel | `Components` |
| `Libraries/` | Window > Common Libraries | `Libraries` |
| `Templates/` | File > New > Templates | `Templates` |
| `Motion Presets/` | Motion Presets panel | `Motion Presets` |
| `HTML/`, `Detection/` | Publish Settings > HTML templates | `HTML`, `Detection` |
| `Publish Profiles/` | Publish Settings > Import profile… / Export profile… | `Publish Profiles` |
| `ActionsPanel/` | Actions panel toolbox, code hints, colouring | `ActionsPanel` |
| `CodeSnippets/` | Code Snippets panel | `CodeSnippets` (per-user) |
| `Commands/` | Commands menu (JSFL) | `Commands` |
| `Tools/` | Extensible tools (JSFL) | `Tools` |
| `WindowSWF/` | Window > Other Panels (SWF panels) | `WindowSWF` |
| `Filters/` | Filter presets | `Filters` |
| `Behaviors/` | Behaviors panel | `Behaviors` (per-user) |
| `FontEmbedding/` | Character ranges for font embedding | `FontEmbedding` |
| `Dictionaries/` | Spelling dictionaries (Hunspell) | — |
| `Swatches/` | The default swatch set | — |
| `Workspaces/` | Saved workspaces | — |
| `SharedObjects/` | Test Movie's local shared objects (`SharedObject.getLocal`), kept between runs; every movie tested shares them by name, as in legacy 5.5. Delete the folder to start afresh. | — |

## ActionScript 3.0 and SWCs

### Without the legacy files

SplashCraft compiles ActionScript 3.0 by itself. It has its own `playerglobal.swc` for every
legacy 5.5 target (SWF Player 9, 10, 10.2, SWF Lite 4) and `airglobal.swc` for AIR 2.5 and
2.6, plus its own builds of TLF's `textLayout.swc` and Flex's `flex.swc` (which `[Embed]`
needs). Nothing needs to be copied for ordinary movies.

The Player menu also has SWF Player 10.3 and 11.0 to 11.9, which legacy 5.5 lacks. Their
documents compile against that player's own classes (`JSON`, Stage3D, workers…), each version
with what it had. A document for a still later player keeps it, and compiles against 11.9's.
Documents for AIR 3 (desktop, Android and iOS) compile against AIR 3.0 to 3.9's classes, by
their SWF version; later AIR versions get 3.9's.
New documents target 10.2, as in legacy 5.5. Legacy 5.5 doesn't know the later players, so
choose 10.2 or earlier for a document you will open there.

### With the legacy files

Copy the whole legacy `Configuration/ActionScript 3.0` folder to
`<settings folder>/ActionScript 3.0`. Then SplashCraft compiles against the legacy SWCs, as
legacy 5.5 does, and publishes runtime shared libraries the way legacy 5.5 does (see
[Runtime shared libraries](#runtime-shared-libraries)). The folder looks like this:

```
ActionScript 3.0/
  FP9/playerglobal.swc
  FP10/playerglobal.swc
  FP10.2/playerglobal.swc
  Fl40/playerglobal.swc
  AIR2.5/airglobal.swc
  AIR2.6/airglobal.swc
  libs/                       (flash.swc, 11.0/textLayout.swc, …)
  flex_sdk/4.0.0/frameworks/libs/flex.swc
  rsls/                       (loader_animation.swf, textLayout_2.0.0.232.swz)
```

Copy it whole, not in part. A document's library path names files such as
`$(AppConfig)/ActionScript 3.0/libs/11.0/textLayout.swc`. Once this folder exists,
`$(AppConfig)` means your settings folder, so a missing file there is an error rather than a
fallback to the built-in copy. If a player's `playerglobal.swc` is missing, the built-in one
is used.

### Your own SWCs

Add SWCs in **File > Publish Settings > ActionScript 3.0 settings > Library path**, as in
the legacy tool:

- A path to a `.swc` file adds that SWC; a path to a folder adds every `.swc` directly in it.
- Relative paths are relative to the FLA's folder; `.` is the FLA's folder.
- `$(AppConfig)` is the settings folder (or the built-in files when there is no
  `ActionScript 3.0` folder).
- Each entry's linkage works as in the legacy tool: *Merged into code* links the classes the movie uses,
  *External* compiles against the SWC without linking it, and *Runtime shared library* is
  described below.

Source paths (folders of `.as` files) follow the same rules.

The Library path tab works as in the legacy tool. Each entry expands to show its link type and,
for a SWC, its RSL and policy file URLs. The buttons above the list are:

- **(i)**: the selected entry's options (double-clicking a row does the same).
- **+**: adds a folder entry; type its path.
- **−**: removes the selected entry.
- **Browse to SWC file** and **Browse to SWC folder**: set the selected entry's path, or add
  an entry when none is selected.
- **↑ ↓**: move the selected entry.

**Library Path Item Options** sets the link type: *Merged into code*, *External* or, for a
SWC, *Runtime shared library (RSL)*. It also lists the RSL's deployment paths (URL and policy
file), and **Reset to defaults** brings back a known SWC's URLs. Only a SWC that the legacy
tool knows, such as `textLayout.swc`, can use the default linkage (**Default linkage** below
the list).

**Export classes in frame** (ActionScript 3.0 Settings) later than 1 splits the code as legacy
5.5 does. Frame 1 gets the classes it needs: the document class (or the main timeline's), the
classes of symbols on the stage before the export frame, and what they use. Every other class
is written at the export frame. Symbols set to *Export in frame 1* but not on the stage are
defined at the export frame, and a symbol not exported in frame 1 is defined, with its class,
where it is first placed. A preloader in the first frames can then show its progress while
the rest loads.

The **✓** next to Document class checks the class. It reports the `.as` file found, a
built-in class, or that the class will be generated on export. The pencil opens the class's
file, or creates one.

### Runtime shared libraries

The legacy 5.5 default links `textLayout.swc` as a runtime shared library (RSL). When a movie's code
uses TLF:

- **With the legacy `ActionScript 3.0` folder**, Publish writes legacy 5.5's preloader around
  the movie, which loads the vendor's `textLayout_2.0.0.232.swz` from the vendor's server or from the copy
  Publish places next to the SWF. Upload both files together.
- **Without it**, and always in **Test Movie**, TLF is linked into the movie, so it plays on
  its own with no extra files.

Both RSL preloader methods are supported (Publish Settings > ActionScript 3.0 > Library path):
**Preloader SWF** wraps the movie as above; **Custom preloader loop** keeps the movie as it is
and adds legacy 5.5's code to its main timeline class that loads the RSLs and sends their
progress events to it.

With the Preloader SWF, a movie of more than one frame can't stream: nothing plays until
the RSLs and the whole movie have loaded. After Publish or Test Movie, legacy 5.5 warns about
this, and so does SplashCraft (Preferences > Warnings turns the warning off). It isn't given
without the legacy folder, where the libraries are linked into the movie. To stream, use
the Custom preloader loop, or link the library into the movie (*Merged into code*).

### Components with compiled clips

ActionScript 2.0 V2 components (Button, CheckBox, ComboBox, List and the others: compiled
clips in the library) are published as legacy 5.5 publishes them, each instance with the
parameters set in **Properties > Component Parameters**. On the stage each instance is drawn
as it will look, by playing it with its parameters.

ActionScript 3.0 SWC-based components (FLVPlayback) are published with their compiled code,
each instance's parameters set as legacy 5.5 sets them, and drawn on the stage with their own
live preview.

ActionScript 3.0 User Interface components (Button, List, ComboBox and the others, from
**Window > Components**) show their parameters in **Properties > Component Parameters**,
under "Component: <name>". A Color parameter is a swatch. A Collection (a List's or
ComboBox's **dataProvider**) shows its items; its pencil opens **Values**:

- **+** adds an item (`label0`, `label1`, …). Each item has a label and a data value to edit.
- **−** removes the selected item, and the arrows move it down or up.
- **OK** keeps the changes as one step.

On the stage each one is drawn as it will look, with its parameters. Published movies
include the components' code, and each instance whose parameters you changed is set up as
legacy 5.5 sets it up.

Other parameters with a pencil open their own editor:

- **Array** (an ActionScript 2.0 List's or ComboBox's **labels** and **data**): **Values**
  lists the values by index. **+** adds `defaultValue`, **−** removes the selected value, and
  the arrows move it. A value may contain commas.
- **Object** (shown as `{name: value,…}`): **Values** lists its members' names and values.
  The names come from the component's definition, so only the values can be changed here.

A **Font Name** parameter has a menu of the device fonts (`_sans`, `_serif`, `_typewriter`
and the three Japanese ones) and the installed fonts; you can also type a name.

A TileList's **dataProvider** works like a List's, its items having a label and a source.

A component made from a symbol in an ActionScript 2.0 document (see Component Definition) is
published with its parameters set when each instance is constructed, as legacy 5.5 sets
them: an Array item by item, an Object member by member, numbers as numbers, empty Arrays
and Objects left out. An instance placed before a parameter was added to the definition
gets the definition's value for it.
- **source** (FLVPlayback's video): **Content Path** takes the video's path or URL; the folder
  button picks a file. With **Match source dimensions** checked, the component takes the
  video's width and height (from its metadata) about its centre. The video's own cue points
  replace the list.
- **skin** (FLVPlayback): **Select Skin** chooses a skin from the menu, **None**, or **Custom
  Skin URL** with its URL. In ActionScript 3.0 documents **Color** sets the skin's colour
  (**skinBackgroundColor**). The dialog previews the chosen skin, its coloured parts in **Color** at
  the instance's **skinBackgroundAlpha**, and gives its minimum size, such as "Minimum
  width: 304   No minimum height". Publishing and exporting the movie put the skin's SWF next to
  it, unless a file with that name is already there; upload both.

You can make your own from a movie clip or button in the library (right-click):

- **Convert to Compiled Clip** adds a compiled clip `<name> SWF` made from the symbol and
  makes every instance of the symbol (on every frame, in every symbol) an instance of it. The
  symbol stays in the library. One Undo takes it back.
- **Export SWC File…** writes the symbol as a component SWC: in ActionScript 2.0 documents its
  movie, catalog and an intrinsic declaration of each of its classes; in ActionScript 3.0
  documents `library.swf` with its classes, ready for a library path.

Both use SplashCraft's own component icon. The SWCs carry no live-preview code, so legacy 5.5
shows a static preview of them.

### Publishing a SWC

In an ActionScript 3.0 document, tick **SWC** in **File > Publish Settings** (next to SWF) to
publish the whole movie as a SWC as well, as legacy 5.5 does: `<name>.swc` (or the name you
give it) beside the FLA, holding the published SWF as `library.swf` and a catalog of its
classes with what each one uses. Add it to another document's library path to use the
classes. With SWC ticked the SWF keeps each class's code in a block of its own instead of
merging it, as legacy 5.5's does. Nothing is written when the movie has compile errors.

### Config constants and the dialect

**ActionScript 3.0 settings > Config constants** lists the `NAMESPACE::NAME` constants the
compiler knows, used for conditional compilation (`CONFIG::DEBUG { … }`) or as values
(`trace(CONFIG::VERSION)`). The list replaces the default one: leave
`CONFIG::FLASH_AUTHORING` in it if your code uses that. A document whose settings name the
ECMAScript dialect (`AS3Dialect` `ES` in its publish profile) is compiled in that dialect, as
legacy 5.5 does.

### Publishing a document that was never saved

**File > Publish** and **Publish Preview** of a document that was never saved write its files
into a `SplashCraft` folder in the system's temporary folder, named after its tab (for
example `Untitled-1.swf`), as legacy 5.5 does.

### Which frames the published images show

The GIF, JPEG and PNG that **File > Publish** writes show the frame the playhead is on in the
current scene, as legacy 5.5's do. The document also saves its playhead and opens at it. An
animated GIF runs from the frame labelled `#First` to the one labelled `#Last` (the first and
last frames when there are no such labels). The HTML **Image Map** template takes its links
from the buttons on the frame labelled `#Map`, else `#Static`, else the last frame. Unlike the
images, it doesn't follow the playhead. Each button counts once, with the first `getURL` in
its script, buttons inside movie clips too; one with a `"GET"` or `"POST"` method doesn't.

With **Match movie** unticked, an image is the **Width** × **Height** you give, and the stage is
stretched to fill it: across to the width and down to the height, each on its own, so a size of
another shape than the stage's distorts the picture.

### GIF colours

A published GIF uses the 216 Web colours, as legacy 5.5's do at its default Standard colors.
In ActionScript 1.0 and 2.0 documents, solid fills take their nearest Web colour and
gradients, bitmaps and see-through fills are dithered. In ActionScript 3.0 documents
everything is dithered. **File > Export > Export Image** as GIF does the same, and its
**Dither solid colors** box dithers the solid fills too: in ActionScript 1.0 and 2.0
documents in legacy 5.5's even 4 × 4 pattern of the two nearest Web colours, in ActionScript
3.0 documents scattered like the rest. A solid's Web colour is legacy 5.5's, which isn't always
the nearest (a level from 32, 80, 128, 192 and 240 up).

Export GIF's other settings are used too:

- **Colors** (4 to 256) writes a smaller table of Web colours, the most used first.
- **Transparent** makes the stage's pixels transparent.
- **Interlace** stores the rows interlaced.
- **Smooth** (on by default) antialiases edges; unticked, edges are hard steps, as in
  legacy 5.5.

**File > Export > Export Movie** as Animated GIF uses the same settings, frame by frame, plus
**Animation** (how many times it repeats, 0 for ever). With **Transparent**, each frame is
drawn afresh with the stage see-through, so a page behind shows through every frame. With a
number of **Colors**, all frames share one table of the colours they use, at most that many.
Identical frames in a row become one frame shown longer.

Export PNG's settings are used the same way: **Colors**; **Filter** (None and Adaptive let
each row take the filter that packs it best, Sub, Up, Average and Paeth use that one filter
for every row); **Interlaced** stores the image interlaced (Adam7), so a browser can show it
coarse first; **Smooth** as for GIF.

**File > Publish** follows the settings Export GIF was last used with (except Dither solid
colors), as legacy 5.5 does, so set Export GIF back to Standard colors with the boxes clear
for the usual published GIF. SplashCraft remembers the Export dialogs' settings, these
included, from one run to the next (in `export.json` in the settings folder).

### Video cue points

Select an FLVPlayback instance (ActionScript 2.0 or 3.0) and open **Properties > CUE POINTS**,
as in legacy 5.5:

- **+** adds an ActionScript cue point ("Cue Point 1", "Cue Point 2", …) and **−** deletes the
  selected one (or right-click it > Delete). Double-click a name to rename it.
- Times show as hours:minutes:seconds:frames at 30 frames a second. Click a time to type a new
  one: the fields count from the right, separated by `:` or `.` (`2:15` is 2 seconds and 15
  frames, `70` alone is 70 frames). The list stays sorted by time.
- The grid below holds the selected cue point's parameters: **+** adds one, double-click edits
  a name or value, **−** removes it.
- The folder button imports the ActionScript cue points of a cue points XML file; the disk
  button exports the list to one.
- Setting the **source** parameter to an FLV with cue points in its metadata replaces the list
  with the video's own **Event** and **Navigation** cue points. They can't be edited; right-click
  one to **Disable** or **Enable** it.
- The search field filters the list by name or type.

For an ActionScript 2.0 FLVPlayback, the pencil on the **cuePoints** row opens the **Cue
Points** dialog as in legacy 5.5. **+** adds "New Cue Point" at 00:00:00.000 and **−** deletes
the selected one; the parameter **+** adds `Name_0`/`Value_0`, `Name_1`/`Value_1`, ….
Double-click a name, time, parameter name or value to edit it. Times are typed in seconds,
with minutes and hours before `:` (`1.5` is 1.5 seconds, `90` is 1:30, `1:2.25` is 62.25
seconds); text that isn't a time becomes 0. After a time changes the list re-sorts and nothing
is selected. Event and Navigation cue points can't be edited. **OK** stores the list, **Cancel**
drops the changes.

The cue points are published with the movie, as legacy 5.5 publishes them.

### Video on the stage

An ActionScript 3.0 FLVPlayback instance shows its video on the stage, as in legacy 5.5. It
shows the first frame of the **source** file until it is played. The file is absolute, or
relative to the document's folder. FLV files in Sorenson H.263, Screen Video or On2 VP6 are shown; for
others (H.264, a URL) the stage shows the component's grey box. Right-click the instance:

- **Play**, **Pause** and **Rewind** run the video on the stage. It stops at its end.
- **Add Cue Point** adds an ActionScript cue point named "New Cue Point" at the video's time,
  in whole seconds.
- **Preview** (ticked) shows the video. Untick it for the component's grey box; the items
  above and Export Frame are then greyed. This isn't saved with the document.
- **Set Source** opens the Content Path dialog.
- **Export Frame** saves the frame shown as a PNG at the video's size, under the name you type.

### Data binding

In ActionScript 2.0 documents, **Window > Component Inspector** (Shift+F7) binds V2 component
instances to each other, as in legacy 5.5. The **Bindings and Schema panel** button on a selected
component's *Instance of* row in the Properties panel opens it too:

- **Bindings**: **+** (or the panel menu's Add Binding…) picks a field of the selected instance;
  **bound to** opens Bound To, where you choose another instance of the scene and its field, a
  path expression, or a constant value. Both list the fields as a tree, so a field under
  another (added with Add field or Import XML schema) can be bound too. It shows by its names
  joined with dots, such as `value.root.dec`. A path expression starts at one of the
  outermost fields, the only ones listed with it. Set the **direction** (in, out, in/out) and a
  **formatter** with its options. **−** removes the selected binding.
- **Schema**: the fields the instance offers, read from its component when it is placed, as a
  tree (click ▼ to hide a field's own fields). **+** adds a field; for each field set its name,
  data type and validation options, required, read only, kind, formatter, encoder, default
  value, path and storage type. **−** removes the selected field.
  - **Add field** (the plus under a bracket) adds a field under the selected one, stored as an
    attribute (shown with `@`). Fields stored as attributes can't have fields of their own.
  - **Import XML schema** (the arrow on the right) replaces the selected top-level field's
    fields with those of a sample XML file. The field becomes an XML field. Its root element,
    the root's attributes (`@`, sorted by name) and its child elements become fields, and an
    element that repeats becomes an Array with a `[n]` field. Values are typed from the
    sample: whole numbers are Integer, decimals Number, words such as `true`, `false`, `yes`
    and `no` Boolean, and anything else String. As in legacy 5.5, the field's own fields and
    settings are replaced without asking (Edit > Undo brings them back).
- **Help on Component** (the panel menu, with a component selected) opens this Help at
  [Components and Common Libraries](#components-and-common-libraries).

A component copied on its scene (Paste, Duplicate, Option-drag) is bound as the original is: give
the copy an instance name of its own, as bindings are published by name. A copy in another scene or
document, or in a duplicated scene, has no bindings.

Bindings belong to scenes and are saved with the FLA as legacy 5.5 saves them; each change is
one Undo step. The first binding adds the **DataBindingClasses** compiled clip to the library:
copy the legacy `Configuration/Data` folder to `<settings folder>/Data` for it, and the legacy
`Classes` folder to `<settings folder>/Classes` for the classes the binding code is compiled
with. Publishing writes legacy 5.5's binding code (the last scene's bindings) and edited
schemas.

## ActionScript 2.0 classes

ActionScript 2.0 is compiled by SplashCraft's own compiler. Classes are searched in this
order:

1. SplashCraft's built-in intrinsic classes (the SWF player API),
2. the document's class path (**Publish Settings > ActionScript 2.0 settings**), relative to
   the FLA,
3. the FLA's folder,
4. `<settings folder>/Classes`.

To use the legacy `mx` classes (V2 components, `mx.transitions` and so on), copy the legacy
`Configuration/Classes` folder to `<settings folder>/Classes`. Scripts that use them are then compiled
with them, as legacy 5.5 compiles them, including the classes they use in turn; a V2
component's classes the scripts also use are compiled from these sources too. Without them,
the Compiler Errors panel names each `mx` class the movie needs and doesn't have; those of a
component in the library come with it.

Class paths and `#include` files may be written with `\`, as documents from Windows have them.

## Components and Common Libraries

- **Components panel** (Window > Components): for ActionScript 3.0 documents, one FLA per
  group in `<settings folder>/Components`, such as `User Interface.fla` and `Video.fla`; for
  ActionScript 2.0 documents, the V2 components' SWC files in its sub-folders (`User
  Interface/Button.swc` and so on). Copy both from the legacy `Configuration/Components`.
  ActionScript 3.0 component SWCs in those sub-folders (`Video/FLVPlaybackAS3.swc`) are
  listed for ActionScript 3.0 documents.
- **Common Libraries** (Window > Common Libraries): the FLAs in
  `<settings folder>/Libraries` (Buttons, Classes, Sounds), from the legacy
  `Configuration/Libraries`.

Some of legacy 5.5's own library files are older binary FLAs; SplashCraft reads those as well.

Items are copied into your document with everything they use. See also
[Compiled clips](#components-with-compiled-clips).

## Component Definition

A symbol's **Component Definition…** (Library item menu) makes it a component.

- **Parameters** are listed in the table. **+** adds a row (`varName`, `defaultValue`,
  Default), **−** removes the selected one, and the arrows move it.
  - **Type** is a menu of legacy 5.5's 19 types (Default, Array, Object, List, String,
    Number, Boolean, Font Name, Color, … Video Preview). Choosing one sets the value to that
    type's default: `0` for Number, `false` for Boolean, `Times` for Font Name, `#000000` for
    Color, nothing for Array, Object, List and the video types, else `defaultValue`.
  - An **Array**'s or **Object**'s value opens **Values**, with **+** (`defaultValue`; an
    Object's `varName` = `defaultValue`), **−** and the arrows. An Object's names can be
    edited here. A **Font Name**'s value has the font menu.
  - A **List**'s value opens **Values** too: tick the choice that is its default.
  - Instances follow the definition: parameters you add, remove or reorder here change in every
    instance. An instance keeps its own value where the parameter's name and type are the same.
- **Custom UI** and **Live preview** (each with **Set…**) name a SWF, as none, an external
  file, or embedded in the document (stored in the FLA's `bin/` folder).
  - Choose the SWF with **Browse…**. A typed path is refused.
  - **Update** reads an embedded SWF again from its file.
  - The live preview is saved but not drawn on the stage.
- **Description** (with **Set…**) is none, a Help panel item (picked from the ActionScript
  reference's tree, such as `Top Level/Array`), or plain text.
- **The icon button** sets the component's icon in the Library: one of the named icons
  (Button Icon, Checkbox Icon, … Buffering Control Icon), or **Custom…** for an 18 × 18 PNG.
- **Options:**
  - Parameters are locked in instances.
  - Display in Components panel, with its tool tip.
  - The edit frame.
  - Require minimum player version and Require minimum ActionScript version, each with its
    menu.

## Dragging from the Library

Drag any symbol, bitmap, compiled clip (component) or video from the Library onto the stage:
the instance is centred where you drop it and selected, as one Undo step. A sound goes onto
the current keyframe instead. Fonts and folders can't be dragged to the stage.

The other way round, drag a selection from the stage onto the Library's list to make a symbol
of it: Convert to Symbol opens, and the selection stays where it was.

## Working in the Library's list

- **Select several items** with Shift (a range) or Ctrl/Cmd (one more, or one less). Delete, Cut,
  Copy, **Move to…** and drags take them all. Dropped on the stage they land at one point,
  selected.
- **Drag items onto a folder** to move them into it, onto an item to put them in its folder, or
  onto the empty part of the list to take them out of their folders. When the name is taken,
  *Resolve Library Conflict* asks: *Don't replace* names the moved item "X copy"; *Replace* puts it
  in the other's place, and the other's instances show it.
- **Double-click a name** to rename it. Double-click the **icon** to edit a symbol, open or close a
  folder, or show a bitmap's, sound's, video's or font's properties.
- **Keys**, after a click in the list: the arrows move (with Shift they extend), Right and Left open
  and close a folder, and Copy, Cut, Paste and Delete act on the list instead of the stage.
- **Duplicate…** asks for the copy's name, type and folder; **Move to…** for the folder.
- **Update…** on bitmaps and sounds lists them with their files, and **Update** reads the ticked
  ones again.

## Library panel columns and search

- **Columns:**
  - **Name**.
  - **AS Linkage**: the item's class.
  - **Use Count**: how many times the item is placed, in the scenes and in symbols.
  - **Date Modified**.
  - **Type**.

  A narrow panel scrolls sideways to show them all. Drag the line at a column header's right
  edge to make the column wider or narrower. Text too long for its column ends in "…": rest
  the pointer on it to see all of it.
- **Sorting:** click a column's header to sort by it, and click it again to reverse the
  order. Clicking another column keeps the direction. Items that tie keep the order they had
  before. Each open folder sorts its own contents.
- **Search:** the box above the columns finds the items and folders whose own name holds what
  you type (case doesn't matter). They are listed without their folders, and the line beside
  the box counts them ("2 items found"). Click × to clear the search.

## Other documents' libraries

- **File > Import > Open External Library** (Ctrl+Shift+O) shows another FLA's library in a
  window of its own, read-only: its folders and items, sorted by name.
- **The Library panel's document menu** (at its top) lists the open documents: pick another
  one to see its library there. You can work on it as on your own: rename, delete, duplicate,
  move items and so on change that document; **Edit** (and the item dialogs) switch to it.
- **Pin current library** (the pin beside the menu): the panel keeps showing its document
  when you switch to another. Unpinned, it shows the active document's library.
- **New library panel** (the button beside the pin) opens another Library panel, floating,
  with its own document menu and pin: for two libraries side by side.

Drag an item from any of these onto the stage to copy it into your document (with everything it
uses and its folders) and place it where it drops; double-click places it at the stage's
centre, and the external library's **Add to Library** copies it without placing it.

Items are matched by their full name (`Shapes/Box` is not `Box`). Items your library already
has unchanged are reused. When one differs, **Resolve Library Conflict** asks:

- **Don't replace existing items** (the default): yours are kept and used.
- **Replace existing items**: everything the copy brings replaces yours; your instances show
  the new contents.
- **Put duplicate items into a folder**: the items your library already has go into
  "Duplicate Items Folder", without their own folders, and the copy uses them; new items keep
  their names.

Pasting elements copied in another document brings their library items the same way, and
asks the same question.

## Dialogs and Undo

While a dialog is open, the panels and the stage behind it wait: shortcuts and clicks don't reach
them. **Enter** is the dialog's OK (or Save, Yes…) and **Escape** its Cancel; in a field of several
lines Enter starts a new line. Find and Replace, the Controller and other documents' libraries can
stay open while you work.

A value you drag or type in a panel is one Undo step, from pressing the mouse until you let go, or
from clicking in the field until you leave it.

**Undo** and **Redo** go to the timeline and frame where the step was made and select what it
changed. History keeps as many steps as Preferences ▸ General ▸ Undo says, 100 at first.

## Edit > Repeat

With nothing to redo, Edit > Redo becomes **Repeat** followed by the last step's name
("Repeat New Layer"): it runs that menu or keyboard command again on what's selected now (a
move by the same distance, another layer, another keyframe). Steps made by dragging on the
stage can't be repeated.

## Importing a sequence of images

When you import a picture to the stage whose name ends in a number (`walk0001.png`,
`frame7.jpg`) and the next number's file is in the same folder, SplashCraft asks, as legacy
5.5 does, whether to import all of the images in the sequence:

- **Yes** imports that file and each following number's file up to the first one missing.
  Each image goes on a keyframe of its own on the current layer, starting at the playhead. A
  frame inside a span becomes a keyframe, and the layer grows if the images run past its
  end. One **Undo** takes the whole import back.
- **No** imports the chosen file alone.
- **Cancel** imports nothing.

**Import to Library** doesn't ask. A PNG imported to the library also gets a graphic symbol,
`Symbol 1`, `Symbol 2` …, holding the picture, as legacy 5.5's menu command makes one.

## Importing GIF and BMP files

An animated GIF becomes a bitmap for each frame and a keyframe for each, as long as its delay. The
frames are put together as legacy 5.5 does it, which is not always as a browser shows them: a frame
with a palette of its own holds only what that frame changes, and the parts a frame clears take
the first frame's transparent colour.

BMP files of 1, 4, 8, 16, 24 and 32 bits are read, also run-length encoded, and keep their palette.
The fourth byte of 32-bit files is the alpha, unless it is 0 everywhere. SplashCraft also reads
BMPs legacy 5.5 refuses (the top row first, version 4 and 5 headers) and shows those with other
colour masks, such as 5-6-5, in their own colours.

## Importing TIFF files

TIFF pictures import as lossless bitmaps. SplashCraft reads every kind legacy 5.5 reads and
more: black and white, grey (2 to 16 bits), palette, RGB and CMYK with or without alpha, CIELab,
float and integer samples, uncompressed, PackBits, LZW, Deflate, JPEG and CCITT Group 3 and 4
data. Black-and-white and grey pictures become palette bitmaps as in legacy 5.5; the others
32-bit bitmaps (an RGB picture's fourth sample is taken as alpha, as legacy 5.5 takes it).
Colours stay as the file has them: legacy 5.5 on the Mac passed them through the system's
colour management, and it showed some CCITT black-and-white pictures inverted.

## Importing SWF files

**File > Import > Import to Stage** (Ctrl+R) **/ Import to Library** takes SWF movies, as legacy 5.5 does:
the movie's frames become keyframes on the current layer (to the library: a movie clip named
after the file); shapes, movie clips and buttons used on several frames become graphic symbols
(a movie clip keeps only its first frame, a button its Up state), others become groups; each
frame of a shape tween becomes a group; bitmaps and static text are kept (a JPEG with an
alpha channel becomes a lossless bitmap keeping its transparency; old SWF 5 fonts keep their
names and characters). Scripts, frame
labels, dynamic text, filters, sounds and video are left out. (File > Open still plays a SWF
in the Test Movie window.)

A SWF published with **Protect from import** is not imported, as in legacy 5.5. Without a
password, an alert says "This file has been protected by its author and cannot be imported."
With a password, **Import Password Required** asks for it. A wrong password gives "Invalid
Entry - Password required" and the dialog asks again; **Cancel** gives the first alert. A
script's `document.importFile` can't answer the dialog: it writes the first message to the
Output panel, imports nothing and returns true (the legacy tool's result too).

## Saving

Saving writes the new file beside the old one and then puts it in its place, so the old one
stays whole if the disk fills up or the program stops. **File > Save All** saves every document
with a file, then asks for a name for each untitled one in turn; **Cancel** ends it. Saving a
read-only file asks for another name, and a file that is open in another tab can't be saved
over.

## Older and damaged files

A binary FLA (made before legacy 5) is converted when it is opened. **Save** asks before it
replaces the original with the converted document, as legacy 5.5 does; use **Save As** to keep the
original. *Don't show again* is *Warn on save for CS4 compatibility* in Preferences > Warnings.
A damaged file, or one cut short, opens with what can be read of it. When parts of a file
couldn't be read, the status line says so on opening and Save always asks,
listing them. Auto-Save leaves such documents alone until you have saved them once. Scripts
(`fl.openDocument`) and the MCP server don't open a damaged file, as they can't ask.

When another program (or version control) has changed a document's file since you opened or
saved it, **Save** asks before replacing it, which legacy 5.5 doesn't, and Auto-Save doesn't
write it. *File > Revert* reads the changed file instead.

## Uncompressed documents (XFL folders)

**File > Save As** can save an **Uncompressed FLA Document (*.xfl)**: naming it `Game` makes a
folder `Game` holding `Game.xfl` and the document's files (`DOMDocument.xml`, `LIBRARY`, `bin`,
…), which version control can track file by file. Open the folder (or the `.xfl` inside it)
with File > Open; **Save** then writes the folder again, removing the files of symbols and
media you deleted and leaving any other files you keep there alone. **Revert**, shared
libraries and the Project panel read these documents too. Scripts do the same with
`fl.saveDocument(doc, "file:///…/Game/Game.xfl")` and `fl.openDocument` on that path.

## Dropping files from the desktop

Pictures, sounds, video and WebAssembly modules dropped on the window are imported: a picture
is centred where you drop it on the stage. Documents, scripts and other files are opened.

## Importing video

**File > Import > Import Video…** opens the video wizard. Pick a video with **Browse…**
(FLV, F4V, MP4, M4V, MOV, 3GP and the other formats its **Enable** menu offers), or give the URL
of a video already on a web or streaming server. A local video can be:

- **loaded with a playback component**: an FLVPlayback is placed on the stage, playing the
  video from its file (or URL). On the next page pick its skin (or **None**, or **Custom Skin
  URL**) and, in ActionScript 3.0 documents, the skin's colour. The skin is copied next to the
  saved FLA; upload it with the SWF and the video. This needs the legacy FLVPlayback SWCs in
  `<settings folder>/Components/Video` (`FLVPlaybackAS3.swc`, `FLVPlaybackAS2.swc`) and the
  skins in `<settings folder>/FLVPlayback Skins/ActionScript 3.0` and `ActionScript 2.0`,
  copied from the legacy `Configuration` folder.
- **embedded** in the SWF and played in the timeline (FLV only; for other formats the wizard
  says so and **Next** stays off): on the next page choose an embedded
  video, movie clip or graphic, and whether to place it on the stage. FLVs in Sorenson H.263,
  Screen Video and On2 VP6, with or without alpha, can be embedded, with MP3, ADPCM, raw,
  Nellymoser, G.711 or AAC sound (legacy 5.5 refuses the last two). With Speex sound turn
  **Include audio** off. H.264 and Screen Video 2 can't be embedded.

**Properties…** on a video in the Library (or its icon double-clicked) opens Video Properties: rename
it, or make embedded video a video object for ActionScript (**Video (ActionScript-controlled)**:
its frames go, its instances become 160 × 120 boxes). For embedded video, **Import…** embeds
another FLV in its place and **Update** reads its source FLV again (each its own Undo step,
at once), and **Export…** saves it as an FLV.

## Convert to Symbol and New Symbol

**Modify > Convert to Symbol** (F8) and **Insert > New Symbol** work as in legacy 5.5:

- **Folder** opens *Move to folder…*: the library root, a new folder (named "untitled
  folder N" unless you name it) or a folder the library has. It goes back to the library
  root each time the dialog opens; *Move to folder…* remembers your last choice.
- **Advanced** (it stays open or closed between uses) sets 9-slice guides and the linkage:
  *Export for ActionScript* fills in the class (ActionScript 3.0: the name without spaces,
  with `flash.display.MovieClip` or `SimpleButton` as the base class) or the identifier
  (ActionScript 2.0: the name). *Export for runtime sharing* also exports for ActionScript;
  *Import for runtime sharing* can't be combined with exporting. A class with no definition
  (no built-in class and no `.as` file by the document or on its class path) asks first, as
  legacy 5.5 does: one is generated when the movie is published. Authortime sharing is
  greyed: set a symbol's source in **Symbol Properties** once it exists.
- The **✓** beside Class or Base Class says where the class is defined: in a `.as` file (its
  path), in a compiled clip, built in ("a native class"), or nowhere (one is generated when
  the movie is published). **✏** opens the class's `.as` file in the Scripts panel; for a
  class with no file it applies the dialog, as OK does, and opens a new script holding the
  class's template. In an ActionScript 2.0 document both say the feature needs ActionScript
  3.0 and offer *Publish Settings…*.

The symbol, its settings and a new folder make one step: one Undo takes them all back.

### Symbol Properties and sharing symbols

**Symbol Properties** (the Library's Properties…) shows the name and type, with **Edit** beside
OK and Cancel: it applies the dialog and opens the symbol. Its **Advanced** section is
Convert to Symbol's (9-slice guides, linkage, runtime sharing, the ✓ and ✏ buttons) plus
**Authortime Sharing**:

- **Source File…** picks another document (`.fla` or XFL) and **Symbol…** one of its symbols
  (with a preview). On OK the symbol takes that symbol's contents, with what it uses; it keeps
  its own name, type and linkage. *File:* shows a source beside the document as `./src.fla`.
  A document can't be its own source.
- **Update automatically** brings the symbol up to date whenever SplashCraft comes back to the
  front and the source symbol has changed since.
- **Library ▸ Update…** on symbols with a source lists them (*Update Library Items*): Update
  brings the ticked ones up to date. As in legacy 5.5, only a source saved since the symbol
  was last changed replaces its contents. Each update is one Undo step.

**Sound Properties ▸ ActionScript** has the same *ActionScript Linkage* and *Runtime Shared
Library* groups as Symbol Properties, with the ✓ / ✎ buttons. Export for ActionScript fills in
the sound's name as its class (ActionScript 3.0; base class `flash.media.Sound`) or identifier
(ActionScript 2.0, where a sound has no class); unticking it empties Class and Base Class.
On OK, a class with no definition on the classpath asks first, as for symbols.

### Swap Symbol

**Modify > Symbol > Swap Symbol**, also on an instance's right-click menu and as **Swap…** in
Properties, makes the selected instances show another symbol of the library: click it and OK, or
double-click it. They keep their place, size and turn, their color effect and their name.

## Reshaping with the Selection tool

Drag a line or a shape's outline where it isn't selected: a point along it bends it, an end
or a corner moves (straight lines stay straight). Hold Alt (Option on a Mac) as you drag a
point to pull out a new corner there. Dragging a selection moves it; with Alt it moves a copy,
and Shift (pressed once the drag has started) keeps the move horizontal, vertical or at 45°.
On some Linux desktops Alt-drag moves the window: change the window manager's modifier key,
or use Edit > Duplicate and move the copy.

Selected lines and fills take the colours picked in the Tools, Color and Swatches panels, as
selected text takes a fill colour. The Info, Transform and Align panels work on them too: Align
moves each separate piece on its own. Until you deselect them, pieces you move or align over
others stay apart from them; after that, fills of one colour that touch are one shape.

Guide layers are selected and edited like any other layer; what is on them isn't published.

## Free Transform on several things

With more than one element selected (or elements and part of a shape), the Free Transform
tool (Q) puts one box round all of them, with a shared transformation point in its middle and
each instance's own point as a small circle. As for a shape, a corner or side scales about
the opposite one and an edge skews about the opposite side; with Alt (Option) both work about
the shared point instead. Dragging just outside a corner turns everything about the shared
point, and the box stays turned until you select something else. Drag the shared point to
turn or scale about another place: unlike legacy 5.5, moving it isn't an Undo step. Each drag
is one History step.

## Editing inside a group

Double-click a group (or select it and choose **Edit ▸ Edit Selected**) to edit its
contents: the edit bar shows **Scene 1 › Group**, the rest of the stage is dimmed, and only the
group's contents can be selected. What you draw goes into the group. Double-click an empty
part of the stage, choose **Edit ▸ Edit All**, or click the scene in the edit bar to leave;
the group is then selected. Going to another frame leaves too, and so does a change to the
Timeline's frames or layers, such as **Insert Keyframe** or a new layer. **Duplicate** and
**Unlock All** act on the group's contents while you are inside it.

With a text field selected, **Edit ▸ Edit Selected** edits its text with the Text tool, the
caret after the last character. Text copied from one field and pasted into another keeps its
formatting; text copied from another program takes the formatting where it is pasted.

A drawing object opens the same way (the edit bar shows **Scene 1 › Drawing Object**). What
you draw inside merges with its shape, and leaving makes it one drawing object again. Everything
done inside becomes one History step when you leave, or none if nothing changed. If it holds
something other than shapes when you leave, it becomes a group (you're asked first). A
rectangle or oval primitive asks to become a drawing object, then opens as one.

Scripts do the same: JSFL `document.enterEditMode()` with a group or drawing object selected
opens it, its contents selected, and SplashCraft stays inside it after the script, as legacy
5.5 does. Inside, a script's drawing goes into the group and `selectAll()` selects its
contents; `exitEditMode()` leaves, the group selected. A script opening or leaving a drawing
object adds an **Enter Edit Mode** / **Exit Edit Mode** History step.

## Selecting between the stage and the Timeline

Selecting something on the stage makes its layer the current one and selects its keyframe's
frames in the Timeline, so what you draw or insert next goes on that layer. Clicking a
layer's name selects all its frames and everything it holds at the playhead; clicking a frame
selects what that layer holds there. Locked and hidden layers' contents are not selected.

## Shortcuts while editing text

While you type in a text field, the keys the field needs (letters, arrows, Delete, Cut, Copy,
Paste, Select All) go to the text; other shortcuts — F5 and the other F-keys, Undo, zooming,
Save, Test Movie — still work and you stay in the field. Each run of typing is its own Undo
step, so Undo takes back what you typed since you last moved the caret. Right-click in the
field for the text menu: Cut, Copy, Paste, Select All and Check Spelling (for dynamic and
input text also Find Previous Link and Find Next Link).

Input methods (Chinese, Japanese, Korean) and accent keys work in stage text: what you are
composing is underlined in the field, and the candidates appear by the caret. The field's font
has to have the characters; choose one that does in Properties.

While the Actions panel's editor has the keyboard, these shortcuts still work: the File menu's
New, Open, Save, Save As, Close, Publish and Publish Settings, Test Movie, Test Scene, Help, the
Timeline's (F5, F6, F7, with Shift too), zooming, and those that show or hide a panel. What you have typed is in
the document before any of them runs. A key the Actions panel has for itself is the panel's:
Command-T checks the syntax, Command-= pins the script.

## Working with several layers

Shift-click a layer's name to select every layer from the current one to it; Command-click
(Control-click on Windows and Linux) to add a layer or take one away. Delete Layer, Cut
Layers, Copy Layers, Duplicate Layers and dragging then act on all of them (dragged layers
keep their order, also when dropped on a folder), and Paste Layers selects all it pasted.
Layer Properties changes only the current layer.

## Pasting frames and layers

Paste Frames puts the copied layers' frames on the layers you selected, from the top one down.
Copied layers left over become new layers just below, with their names; a layer left over is
cleared at the selected frames. With one frame selected, the copied frames take its place and
the rest of its span goes on after them; with several, they replace the selected frames. An
empty layer you haven't named takes the copied layer's name.

Copied frames, layers, motion and properties can be pasted in another open document. The
library items they use come along; if that document has different items with the same names,
the paste asks what to do.

Drag along the eye, lock or outline column to hide, lock or outline every layer you pass, in
one step. Drop a layer on the trash can to delete it, and double-click a layer's icon to open
Layer Properties.

Right-click a layer's name for the layer menu. **Guide** and **Mask** are ticked on a guide or
mask layer, and picking them again makes it an ordinary layer. Guide is offered for ordinary
and guide layers, Mask for ordinary and mask layers, **Add Classic Motion Guide** for ordinary
layers only, and **Show Masking** for a mask and the layers it masks: it locks them so the
stage shows the masking (unlock them to edit). On a folder, a guided or a masked layer the
others are greyed, as in legacy 5.5.

Layer Properties' **Layer height** (100%, 200% or 300%) makes the layer's row in the Timeline
two or three times as tall: its name and buttons stay at the top, the keyframe markers sit at
the bottom, and a sound's waveform grows with the row, so it's easier to read.

## Several frame ranges

Command-click a frame (Control-click on Windows and Linux) to add it to the frames already
selected, on any layer, or to take a selected frame out; Command-drag to add a block of
frames. Insert Frame, Remove Frames, Clear Frames, Clear Keyframe and Convert to Keyframes or
Blank Keyframes then work on each range in turn, from the top layer down and left to right,
as one Undo step; Insert Keyframe and Insert Blank Keyframe add one keyframe at the playhead
on each layer with selected frames. Cut, Copy and Paste Frames, Reverse Frames, the tweens and
Copy Motion need a single range and are greyed. In a motion tween, or with Span based
selection on, Command-click still selects just the frame clicked.

Dragging a layer to just below a mask or guide layer, or below the last layer it masks or
guides, joins it when the pointer is to the right (the drop line starts indented, with a
small circle): the layer becomes masked or guided, and a plain guide layer becomes a motion
guide. With the pointer further left it goes beside them as an ordinary layer.

To give a motion tween a path you drew, select the stroke, copy it, click a frame of the
tween span in the Timeline and paste: the stroke's shape becomes the path, starting where the
object is, and the object moves along it at an even speed. The stroke itself stays where it
was.

The current layer's motion path shows as a dotted line, with nothing selected too. Drag the
path where it isn't selected to bend it. Click it (away from the object) to select the path
on its own: it turns solid and Properties shows the Motion Tween settings. Then drag it, or
press the arrow keys (Shift for 10 pixels), to move the whole tween; press Delete to take the
path away (the object stays where it starts, and the span stays a motion tween); Copy it to
paste the path elsewhere as a hairline stroke in the layer's colour; or, with the Free
Transform tool, drag a handle of the box round it to stretch it from the other side, drag just
outside a corner to turn it about its centre (Shift for steps of 45°), or drag an edge between
the handles to skew it. **Modify ▸ Transform** ▸ Rotate 90°, Flip and Scale and Rotate… turn
the path the same way. The object moves with the path's start but doesn't turn. Clicking
anything else lets the path go.

## Holding Command (Control) for the Selection tool

With most tools, holding **Command** (**Control** on Windows and Linux) gives you the
Selection tool until you let go: click, drag or marquee as with the Selection tool, then carry
on with your tool. With the Pen tool (and the anchor point tools) you get the Subselection
tool instead. Free Transform, Gradient Transform, Subselection and Bind keep their own
meaning for Command. Nothing changes while you are typing text or drawing a path with the Pen.

## Editing points with the Subselection tool

Click a shape's outline to show its anchor points, click one to select it, Shift-click to
select more. Dragging a selected point moves all the selected ones; the arrow keys move them
by a pixel (with Shift, ten); Delete removes them together with the lines that end there.

A selected point on a curve shows its handles, and the far handles of the curves meeting
there. Dragging a handle of a smooth point (its two handles in line) turns the other handle
with it, keeping that one's length. Hold Alt (Option) as you start the drag to move one
handle alone: the point becomes a corner, and after that each of its handles moves on its own.

To curve a corner, hold Alt (Option) and drag the point itself: two handles come out of it, one
under the pointer and one opposite. Dragging a line or curve between two points moves the whole
outline with its fill, as in legacy 5.5; to bend one, use the Selection tool.

## The Eyedropper

Click a fill to take it for the Paint Bucket, or a stroke to take it for the Ink Bottle. Click a
text to go on with the Text tool in its font, size, alignment and color; with a text selected,
the click gives it the color only. Shift-click anything to use its color for both the stroke and
the fill; the stroke keeps its weight and style, and the Eyedropper stays chosen.

## Drawing a rectangle or oval of a set size

Alt-click (Option-click) the stage with the Rectangle or Oval tool, or with the Rectangle
Primitive or Oval Primitive tool, to open **Rectangle Settings** or **Oval Settings**. Enter
the width, height and (for rectangles) corner radius. **OK** draws the shape at the click,
centred on it with **Draw from center**. The primitive tools draw a primitive, and the
corner radius you enter applies to that rectangle only. The PolyStar tool has no such
dialog, as in legacy 5.5.

## The Pen tool on existing paths

When you're not drawing, a Pen click on a line or outline shows its points. Click the path
again to add a point, click a point to delete it (a curve point first becomes a corner). Click
the end of a path to carry on drawing from it. While drawing, Alt (Option) as you drag out a
point moves only its outgoing handle; Ctrl (Command) clicking ends the path open, as do
Enter, Escape and a double click.

## Text in Properties

For the Text tool or a selected text field, the top of the Properties panel has the field's
**instance name** (dynamic and input text), **Classic Text** (TLF text isn't available),
the type menu (**Static Text**, **Dynamic Text** or **Input Text**) and, for static text,
the orientation button. Position and size come next, then Character, Paragraph and the
options, then Filters.

You can type in **Family**: the beginning of a font's name is enough. **Target** takes any
window or frame name, once the text has a **Link**.

## Text links and options

Properties' **Link** and **Target** make static or dynamic text (or the selected characters)
a link; a static text with a link, in a device font (`_sans`, `_serif`, `_typewriter`), or set
to **Use device fonts**, is published as a read-only text field, as legacy 5.5 publishes it.
Text all in device fonts adds no letter shapes to the SWF: the player draws it with the
viewer's own fonts. A dynamic or input text field in several styles keeps them only with
**Render text as HTML** on; without it the field is all in its first characters' style. Input text's **Behavior** includes **Password**. In
ActionScript 2.0 documents, dynamic and input text have a **Variable** field (greyed and empty in
ActionScript 3.0 documents, which have no text variables).

## Tool settings in Properties

With nothing selected, the Properties panel shows the current drawing tool's Fill and Stroke
(what the tool doesn't use is greyed): what you set there is what the tool draws with next.
The Pencil and Brush also have **Smoothing** (0–100): higher values smooth what you draw more
(the Pencil in its Smooth mode). Double-click the Eraser tool to erase everything on the
current frame of every unlocked, shown layer.

The PolyStar tool, and any extensible tool with settings, has **TOOL SETTINGS ▸ Options...**:
the **Tool Settings** dialog lists the tool's settings (for the PolyStar: **Style**, polygon or
star; **Number of Sides**, 3–32; **Star point size**, 0–1). OK keeps them, a number outside
its range brought within it; Cancel leaves them as they were.

## More in the Properties panel

- **Several things selected** show **Mixed**: X, Y, W and H for them all (W and H scale them
  about their top left). When all are symbol instances it also has the behaviour menu (blank
  when they differ), Color Effect, Display and Filters; each change applies to every one.
- **Shape parts** selected show their X, Y, W and H (without the strokes' widths) above Fill
  and Stroke.
- **Tint** has Red, Green and Blue sliders for the tint colour.
- **Render ▸ Export as Bitmap** and **Cache as Bitmap** have **Transparent** or **Opaque**
  and, when opaque, the background colour.
  - **Export as Bitmap:** a published movie shows the instance as a picture made when
    publishing. That picture includes its scale, rotation, colour effect and filters, and
    the background colour when opaque. It shows the clip's first frame and doesn't play.
  - **Cache as Bitmap:** the background colour is published for SWF Player 10.2 and
    later.
- The **Style** menu has **Hairline** (the thinnest line at any zoom; the Stroke field shows
  0.10). The pencil beside it opens **Stroke Style**: the type and its settings, Thickness,
  Sharp corners and a preview (Zoom 4x).
- Text: **Embed...** opens Font Embedding; **T¹** and **T₁** make the selected characters of
  static text superscript or subscript (smaller, raised or lowered). Justified text widens
  the spaces of each wrapped line to fill the width; a paragraph's last line stays as it is.
- An instance's or frame's header has the **Actions panel** button (↗).
- A bone shows its **Angle** beside its Length.

## Modifier keys while drawing and selecting

- **Free Transform:** Option (Alt) and a drag just outside a corner turns about the opposite
  corner. A double-click on the transformation point (the circle) puts it back on the
  registration point. Command (Ctrl) and a drag of a shape's corner or side handle distorts
  it, as the Distort option does; with Shift too, or Shift in Distort mode, a corner tapers.
- **Free Transform ▸ Envelope:** points of the shape move with the envelope, but straight
  lines stay straight between their moved ends. A line along the outline that runs from one
  envelope anchor to the next (or from corner to corner) follows the envelope's curve there.
  So does a line inside the shape running the same way across that half of the box, once that
  side's round tangent handle is pulled away. To bend a shape smoothly, give it more points
  first.
- **Modify ▸ Combine Objects ▸ Delete Envelope** puts a drawing object back as it was before
  its first envelope or distortion, where it is now. It works until you close the document, or
  change the object's outline in another way; a copy of the object can't go back.
- **Onion Skin** (the buttons under the Timeline) fades the frames between the markers, the
  oldest most. A locked layer shows only the current frame. **Edit Multiple Frames** shows each
  tween and armature at its keyframe only, when that is between the markers: moving it there
  moves the keyframe, and the tween's later property keyframes stay where they are; a moved
  part of an armature moves in every pose.
- **Pencil, Brush, Eraser:** hold Shift as you start a drag for a straight horizontal or
  vertical stroke.
- **R, O, B:** each gives the tool it gave last (Rectangle or Rectangle Primitive, Oval or Oval
  Primitive, Brush or Spray Brush); press it again for the other one.
- **Tab / Shift-Tab** with the Selection tool select the next / previous object (not raw
  shapes).
- **Editing text:** Option (Alt) ←/→ moves by words and Option-Delete deletes one; Cmd (Ctrl)
  ←/→ goes to the line's ends, ↑/↓ to the text's; Shift selects as it goes.
- **Pixel grid**: with **View > Snapping > Snap to Pixels** on, at 400% and more the stage
  shows a grey line round every pixel. Hold **X** to hide it; hold **C** to hide it and turn
  pixel snapping off meanwhile (C also chooses the Convert Anchor Point tool).
- **Modify > Shape > Optimize…**: with **Show totals message** on, an alert gives the curves
  before and after and the reduction. A cubic drawn as several quadratic pieces counts as one
  curve. The dialog opens at strength 0 with **Preview** on: a strength you set is shown on the
  stage at once (an *Optimize Curves* step while the dialog is open); OK keeps it, Cancel or
  unticking Preview undoes it. A lone oval or circle is already as smooth as it gets and stays as it
  is. Curves become one cubic between each crossing and the shape's leftmost, rightmost,
  top and bottom points, whatever the strength. Lines over 30 px stay lines, and the shorter
  lines between them become smooth cubics, cut into more pieces at lower strengths.
  **Use multiple passes** gives the same result as one pass.
- **Modify > Shape > Advanced Smooth…** and **Advanced Straighten…** have the same **Preview**,
  ticked each time they open.
- Right-click a row of the **Movie Explorer** or **Motion Presets** panel for its menu. The
  **Scripts** panel's **Run Script** runs a JSFL file on the open document. Right-click in
  the **Output** panel for Copy (the selection, or all of it), Clear, Find… and Find Again.
  Its panel menu's **Filter Level ▸ None** drops what a tested movie says.
- The Movie Explorer's Show buttons show text, symbol instances (buttons, movie clips and
  graphics), ActionScript, media (video, bitmaps and sounds), and layers and frames. The last
  button, **…**, opens **Movie Explorer Settings** to tick each kind on its own, and the
  context: movie elements, symbol definitions or both.
- In the **History** panel, click a step to select it (Shift-click and Ctrl-click take more);
  the marker at the left shows where the document is: click or drag beside the steps to go
  back or forward. Copy Steps, then **Edit > Paste in Center** in this document or another,
  runs the steps there as one step. Arrow keys pressed in a row are one step. **Clear
  History** asks first.
- The **Actions** panel's **Pin** keeps the script showing in a tab of its own, whatever you
  select; pin as many as you like. The first tab follows the selection. Pin again, or **Close
  Script** in the panel's menu, closes it; **Close All Scripts** closes them all.
- The **History** panel's **Replay** button replays the selected steps, as Replay Steps in
  its menu does.
  After replaying, Edit > Repeat Replay Steps runs the same steps again.
- **Save As Command** in the History panel puts the selected steps in the **Commands** menu under
  a name. Steps a script can't repeat are left out, and the dialog says how many. It asks before
  replacing a command of the same name.
- Click a row of the Movie Explorer to select what it stands for, when it is in the current
  frame; a scene's row goes to the scene. Shift-click takes all the rows between, Ctrl-click
  (Command-click) one more. Double-click to go there: a symbol opens, a script shows in the
  Actions panel, and a text field's text or a scene's name can be changed. The line at the
  bottom says where the row is. **Find** looks through whole scripts.
- The Movie Explorer's **Edit in New Window**, on a symbol instance's row or a symbol
  definition's, opens the symbol in another window (tab) of the document, its contents
  selected, as the stage menu's does. **Go to Symbol Definition** works on an instance's row
  while the definitions are shown, **Select Symbol Instances** on a definition's row.
  **Rename** renames the symbol on a symbol's row and the scene on a scene's row. **Edit in
  Place** on a definition's row edits the symbol in place at its first instance in the
  current scene. Edit in Place, from the explorer or the menus, leaves the symbol's contents
  selected.
- **Window > Workspace > Manage Workspaces…** lists your saved workspaces: **Rename…** gives
  one a new name, **Delete** removes it (after asking). A workspace name can't be empty or
  hold any of `\ / : * ? < > | "`; New Workspace with a name in use asks whether to
  overwrite it.
- **View > Grid > Edit Grid…**: **Show over objects** draws the grid over the artwork (for
  every document). **Snap accuracy** sets how close to a grid line a point must come to snap
  to it, in screen pixels whatever the zoom: under 4 for *Must be close*, 10 for *Normal*, 16
  for *Can be distant*. *Always Snap* takes it to the nearest line however far. The document
  keeps the setting. **Edit Guides…**' Snap accuracy does the same for guides.
- **Rulers** mark the edges of what you move, draw or drag a marquee around; the marks stay
  until you next press on the stage.
- **Save Default** in **Edit Grid…**, **Edit Guides…** and **Edit Snapping…** keeps the
  dialog's settings, as they stand, for every new document (File > New, the New Document
  dialog, and scripts' `fl.createDocument()`). The dialog stays open, and the document you
  are in changes only with OK. Edit Snapping's Save Default includes Snap to Grid and Snap to
  Guides. Show over objects is not part of it: it already applies to every document.
- **View > Snapping > Snap Align**: while you drag elements, or selected parts of a shape,
  their edges line up with other objects' edges and the stage's when they come within a few
  pixels, and a dashed guide shows the line. A part lines up by its own bounds, not by
  its shape's. Snap Align works only while **Snap to Objects** is off: with it on, the dragged
  point snaps to objects instead.
- **Snapping raw shapes** (View > Snapping > Snap to Objects): hold a selected fill or line by
  one of its corners, or by its middle, and that point snaps to other corners and edges; held
  anywhere else it doesn't. The end of a line, a corner being reshaped and an anchor point
  dragged with the Subselection tool snap too. A side being bent doesn't.
- **Modify > Bitmap > Trace Bitmap…**: **Preview** traces the bitmap on the stage while the
  dialog stays open. OK keeps the preview if the settings haven't changed since; Cancel
  takes it back.
- **Library**: a symbol with more than one frame has **Play** in its right-click menu and
  Play / Stop buttons at the top right of the preview; it plays once at the document's frame
  rate.
- **Timeline options menu > Scrub Audio**: dragging the playhead plays one frame of each
  stream sound under it. This is SplashCraft's own: legacy 5.5's menu resources list it, but
  the application never shows it.
- **Publish Settings**: the folder button beside *Output file* chooses where the file is
  published (a file in the document's folder is kept as its name). GIF's *Colors* and PNG's
  *Colors and Filter* keep Transparent, Dither, Palette Type, Max colors, Palette and Filter
  Options with the profile; publishing doesn't use them, as in the legacy application. The
  wrench beside *Include XMP metadata* opens File Info.
- **File > Import > Import Video…** ends with a *Finish Video Import* page summing up what will
  be made; *Back* returns to change it.

## Zoom and Hand tools

- **Zoom tool** (Z): a click doubles the magnification and brings the clicked point to the
  middle of the view; with the **Reduce** option (or Alt held) it halves it. Drag a rectangle
  to fill the view with it. Magnification runs from 8% to 2000%.
- **View > Zoom In / Zoom Out** double and halve it about the middle of the view.
- Double-click the Zoom tool's icon for 100%, the **Hand tool**'s (H) to fit the stage in the
  window. Drag with the Hand tool, or hold Space, to scroll.

## Colour swatches

Every colour button, the Tools panel's **Stroke** and **Fill** among them, is a swatch. Click
it for a pop-up under it, as in legacy 5.5:

- **The swatches:** the document's colours (those of the Swatches panel), the current one
  framed in white. For a fill or a stroke, the gradients follow under them.
- **The header** shows the colour under the pointer and its hex. Move the pointer anywhere in
  the window, over the stage or a panel, and the header shows that colour.
- **Picking:** click a swatch, or anywhere else in the window, to take the colour under the
  pointer; the click does nothing else. **Escape** does the same. Outside the window nothing
  can be sampled, and the colour stays.
- **Hex:** click the hex value, type six digits (`#` optional) and press Return.
- **Alpha:%** (fill, stroke, text, filter and tint colours; not while a gradient is set): click it, type a percentage and
  press Return. It applies with the colour shown when you clicked it.
- **No Color** (the box with a red line; fill and stroke only) takes the fill or stroke
  away. In Properties it is there for primitives only, since a shape keeps its fill and
  stroke.
- **The colour wheel** opens the Color panel's picker in the pop-up; **OK** takes its
  colour.

In the Color panel, the pencil and the bucket choose whether the panel sets the stroke or the
fill. The swatches beside them open the same pop-up, and picking a colour there chooses that
one. The **Swatches** panel sets the same one: a colour or gradient for the stroke keeps its
weight and style. As in legacy 5.5, a click in Swatches does nothing while the stroke or fill it
sets has no colour: give it one in the Color or Tools panel first. A stroke you take away keeps
its weight and style until it has a colour again. **Add Swatch** in the Color panel's menu keeps
the colour of the one chosen.

A fill picked in Properties for a selection becomes the Tools panel's fill too.

## Color panel

- **Stroke or fill:** the pencil and bucket buttons at the top left choose what the panel
  edits: the stroke or the fill. Each shows its colour (or bitmap) beside it.
- **Type:** the menu beside them sets the chosen one to None, Solid color, Linear or Radial
  gradient, or Bitmap fill. A stroke can be a gradient or a bitmap too. A shape tool fits
  the stroke's gradient to the shape it draws, the stroke's width included. A script's
  `addNewRectangle`, `addNewOval` and `addNewLine` don't fit it, as in legacy 5.5.
- **Colour picker:** the colour field and the slider beside it, with **H**, **S**, **B**
  (hue in degrees, saturation and brightness in percent) and **R**, **G**, **B** (0–255).
  The radio button picks what the slider sets; the field sets the other two (with R, the
  field is blue across and green up). Type a colour in **#** (six hex digits) or drag the
  numbers. **A** is the alpha. The panel keeps your radio choice.
- **Solid color** shows the colour in a large swatch under the picker, over a light grid
  when it isn't opaque. Switching back to Solid color gives the last solid colour.
- **Gradients:** Flow (Extend, Reflect or Repeat) and Linear RGB beside the type menu; the
  gradient bar under the picker, its stops below it. Click a stop to edit its colour with
  the picker, drag it to move it, or drag it down off the panel to remove it (two stay).
  Click the bar to add a stop there, with the colour at that point (up to 15). A new
  gradient is black to white; switching back to a gradient gives the last one.
- **Bitmap fill** shows the library's bitmaps; click one to fill with it. **Import…** (or
  Bitmap fill with no bitmap in the library) imports an image to the library, as File ▸
  Import ▸ Import to Library does (a PNG with a graphic symbol holding it), and fills with
  it.
- **Buttons:**
  - **Black and white** gives a black stroke (turned back on if it was off) and a white fill.
  - **No color** turns off the chosen one.
  - **Swap colors** exchanges the stroke's and the fill's paint.

  The same buttons in the Tools panel do the same.

## Font Embedding

Text ▸ Font Embedding (or **Embed...** in a text field's Properties) lists the library's font
symbols, grouped by family. **+** adds a font with the settings shown and **−** deletes the
selected one.

- **Options:** the font's name, family and style, the character ranges to embed (each shows
  how many of its characters the face has), extra characters to include, and the face's
  copyright.
- **ActionScript:** the font's linkage, for using it from ActionScript. An exported font is
  published with the characters chosen, or every Latin character it has when none are.
- **OK** makes all the changes as one History step. **Help** opens this section.

## Compiler Errors

- **Rows:** publishing's errors and warnings, in timeline order: scenes in order, the top layer
  first, then by line. The first row is selected.
- **Columns:** Location and Description. Drag the line at a column header's right edge to
  resize the column. Text too long for its column ends in "…"; rest the pointer on it to see
  all of it.
- **Buttons at the top right:**
  - **Go To Source** (also a double-click on a row) opens the script in the Actions panel at
    the error's line: the frame's, or the button's or movie clip's, which is selected. An
    error in a class file or an included file opens that file in the script editor.
  - **Go To Previous** and **Go To Next** select the row before or after and go to its
    source.
  - **Clear** empties the list.
- **"This block is longer than 32 KB"** (64 KB for a function): an ActionScript 1.0 or 2.0
  script longer than a SWF can hold in one piece. Legacy 5.5 publishes it without a word and
  the movie goes wrong there. Divide it into several functions or frames.
- **"N Error(s)" and "N Warning(s)"** at the bottom show or hide errors or warnings.
- **Right-click on a row**, and the panel menu: Copy (the location and description), Clear,
  and the Go to commands, as in legacy 5.5. JSFL's `fl.compilerErrors.save()` writes the rows
  to a file as legacy 5.5 does.

## Info panel

- **W, H, X and Y** at the top are the selection's size and place. Type in them to change it.
  The small grid picks whether X and Y are the top-left corner or the centre. "Centre" is
  the transformation point (the white circle the Free Transform tool moves), as in legacy
  5.5, and typing W or H scales about it.
- **R, G, B and A** show the colour of the topmost thing under the pointer, not the pixel
  you see:
  - A fill gives its own colour and alpha. A half-transparent red over blue reads as red at
    50%.
  - A stroke gives its colour, and text gives its colour anywhere in its box.
  - Inside a symbol, the instance's color effect is applied. A 50% fill in an instance at
    50% alpha reads 25%.
  - Gradient and bitmap fills read 0, 0, 0 and 0%, as in legacy 5.5.
  - Over the empty stage or the pasteboard, each one shows "-".
- **X and Y** beside them are the pointer's place.

## Magic Wand

Break a bitmap apart (**Modify > Break Apart**), choose the **Lasso** (L) and turn on its
**Magic Wand** option. Over the bitmap the pointer becomes a wand; a click selects the
connected area whose colour is close to the clicked pixel's, and each further click adds
another area (as in legacy 5.5, with or without Shift). Click empty stage to deselect. Then
delete, move, or fill the selection as with any part of a shape. Dragging still draws a lasso.

**Magic Wand Settings** (the button below it) sets the **Threshold** (0–200, default 10: a
pixel joins when its red, green, blue and alpha differences add up to at most three times
the threshold) and the **Smoothing** of the selection's outline: Pixels follows the pixel
edges exactly; Rough, Normal and Smooth round it off.

## Shape hints

On the first keyframe of a shape tween, **Modify > Shape > Add Shape Hint** (Ctrl+Shift+H)
adds a hint (a, b, c, …) in the middle of the shape, and on the tween's end keyframe. Drag it
with the Selection tool to a point of the start shape, then go to the end keyframe and drag
it to the point that should become: a placed hint turns yellow on the start keyframe and
green on the end one (red while it isn't on the outline); hints snap to the shapes' corners.
As in legacy 5.5, place them counter-clockwise from the top left. Right-click a hint for Add
Hint, Remove Hint, Remove All Hints and Show Hints, or drag a hint out of the stage's view to
remove it; **Modify > Shape > Remove All Hints**
and **View > Show Shape Hints** (Ctrl+Alt+H) work as in legacy 5.5. The tween is paired again
after every change, on the stage and in the published movie.

## Spray Brush and Deco

The **Spray Brush** (in the Brush tool's group) sprays dots in its colour, or copies of a
library symbol (Properties > Edit…, then pick it in **Select Symbol**), over an elliptical brush (Width, Height, Brush angle),
with Scale, Random scaling, Rotate symbol and Random rotation. Each stroke becomes a group.

The **Deco tool** (U) has legacy 5.5's 13 drawing effects, chosen in Properties:

- **Vine Fill**: click inside a fill (or on the empty stage) to grow a vine of leaves and
  flowers that fills it, with Branch angle and colour, Pattern scale and Segment length.
  With **Animate Pattern**, the vine grows over the timeline: from the current frame, a
  keyframe every **Frame step** growth steps, each adding what grew since.
- **Grid Fill**: click to fill the area with tiles (four, each on or off with its colour) in
  a Tile, Brick or Floor pattern, with spacing, Pattern scale, Paint over edge and Random order.
- **Symmetry Brush**: drag to paint copies of a small square reflected across a line or a
  point, rotated around a centre, or repeated on a grid; drag the green handles to move the
  centre and change the axis and the number of copies. Test collisions skips copies that
  would overlap.
- **3D Brush**: sprays up to four objects, smaller towards the stage's top (Perspective).
- **Building Brush**, **Tree Brush** (20 styles), **Flower Brush** (four types),
  **Decorated Brush** (20 line styles), **Flame Brush** and **Lightning Brush**: drag to draw
  along the stroke (a building or tree grows as tall as you drag).
- **Fire Animation**, **Smoke Animation** and **Particle System**: click to make an animation,
  a keyframe a frame from the current frame on.

Vine Fill's leaf and flower, Grid Fill's tiles, the Symmetry Brush's module, the 3D Brush's
objects and the Particle System's particles can be library symbols instead of their default
shapes: click **Edit…** beside one and pick a symbol in **Select Symbol** (the library as
a tree of its folders, with a preview of the one picked; double-click or OK). Tick
**Default shape** to go back.
The copies are instances of the symbol, placed by its registration point.

The random numbers start the same way as legacy 5.5's, so the patterns look alike, though
not shape for shape.

## 3D movie clips

In ActionScript 3.0 documents, movie clips can be turned and moved in 3D, as in legacy 5.5:

- The **3D Rotation tool** (W): click a movie clip, then drag the red line (X), the green
  line (Y) or the blue circle (Z) to turn it about that axis, or the orange ring to turn it
  freely. Drag the centre point to move the point it turns about.
- **Global Transform** (the button under the tools, or D): on, the tools turn and move
  along the stage's axes; off, along the clip's own (the rings become ellipses).
- The **3D Translation tool** (G): drag the head of the red arrow (X) or the green
  arrow (Y), or the blue dot (Z: down brings it nearer).
- **Properties ▸ 3D Position and View**: the clip's 3D X, Y and Z, its size as seen, and the
  document's perspective angle and vanishing point (Reset puts the point back in the
  stage's centre).
- **Window ▸ Transform**: 3D Rotation X, Y, Z and the 3D Center point.

The stage draws the clips in perspective, clips inside other symbols too, and motion
tweens converted to 3D (Rotation X, Y and Z, Z depth) frame by frame. On a frame of a 3D
tween, the 3D tools, Properties and the Transform panel add property keyframes there (a
turn keys the rotation, a move keys X, Y and Z), as the Motion Editor would. In a motion tween
that isn't 3D yet, X and Y move its path, and a turn or a Z makes it a 3D tween.

Moving, aligning and rotating a 3D clip go after its 3D turn; scaling, skewing, *Flip* and
*Rotate 90°* go before it, in the clip's own plane. *Modify ▸ Transform ▸ Remove Transform* takes
the 3D away, as does making the clip a graphic or a button. Filters are worked out on the clip
and turned with it.

When published, each
frame with a 3D clip sets the clip's 3D matrix in code on a layer of its own (and the
perspective, if it isn't the default); the player's own 3D does the rest.

3D clips inside graphics and buttons are published in 3D too, by the code of the timeline the
graphic or button is on. A 3D clip can't be a mask in a movie: the player shows all that is
masked, though the stage shows it masked.

## Find and Replace

**Edit > Find and Replace** (Ctrl+F) opens a floating panel, as in legacy 5.5. Search in the
whole document (its scenes, then its symbols) or the current scene, for the items below. The
results list's columns can be resized at their header's edges, and text cut short with "…"
shows in full when you rest the pointer on it.

- **Text**: in text fields; layer names, frame labels and components' parameter values
  (Frames/Layers/Parameters); and scripts (all of a script, or only its strings). Replace
  changes parameters that hold text; others (true/false, a list's choice) are only found. Whole word, Match case and Regular
  expressions (a replacement can use `$1`, `$2` for the groups).
- **Font**: text using a font, a style and/or a size range; Replace with another font, style
  or size (unticked: kept the same).
- **Color**: text, fills and strokes in a colour.
- **Symbol, Sound, Video, Bitmap**: uses of a library item; Replace with another one swaps
  them.

**Find All** lists every match (Location, Matched Items, Type); click a row to go to it.
**Find Next** (and **Edit > Find Next**, F3) goes to the next one, selecting it; with **Live
edit** a text match opens its field with the match selected. **Replace** replaces the match
found last and goes on to the next; **Replace All** replaces every match as one undo step.

## Accessibility

**Window > Other Panels > Accessibility** (Shift+F11) sets accessibility for the document
(nothing selected), a movie clip or button, and input and dynamic text. Input text has
Name, Description, Shortcut and Tab index; dynamic text has Description and Tab index;
static text has none. Unticking **Make object accessible** greys out the other fields. A
change made in the panel gives an object without an instance name one, as legacy 5.5 does:
`Text3`, `MovieClip4`, `Button5`, … numbered for each document (from 1 plus its library items and
symbol instances), without checking other names. **View > Show Tab Order** shows the tab
index of instances and text fields. Legacy 5.5 saves a text field's name, description and
shortcut empty; SplashCraft saves them.

## Behaviors

**Window > Behaviors** (Shift+F3), in ActionScript 2.0 documents: select a button or movie
clip instance (or nothing, for the current frame) and click **+** to add a behavior: a
ready-made piece of ActionScript, such as Go to and Play or Go to Web Page. A behavior with
settings asks for them first (a movie clip target is picked from the tree, as a relative or
absolute path). The behavior goes into the instance's `on (release)` handler (or the frame's
script), between its `//… Behavior` and `//End Behavior` comments; the panel lists them,
and you can change a behavior's event, move it up or down, or delete it (−). Double-click a
behavior's Action to change its settings: its dialog opens with them as they are.

Anything else selected (a shape, a group, text, several objects) shows **Non-symbol
Selection**. Adding a behavior then turns the selection into a movie clip (**Symbol 1**, …,
registered at its centre) without asking, as legacy 5.5 does, and the behavior goes on it.
Cancelling the behavior's settings puts the selection back as it was.

*On Key Press* asks for the key: press it (a letter, or a key such as Left arrow). As in
legacy 5.5, a named key is written as `‹Left›` with angle quotation marks, which the
ActionScript 2.0 compiler rejects ("Invalid key code"); change them to `<Left>` in the
Actions panel if you want the movie to publish.

SplashCraft has a few behaviors of its own. To use legacy 5.5's full set, copy its per-user
`Configuration/Behaviors` folder into the settings folder.

## Strings

**Window > Other Panels > Strings** (Ctrl+F11) keeps a document's text in several languages.
In **Settings…**, add the languages (and choose how the strings are replaced and the default
runtime language). Select a dynamic or input text field, give it an **ID** and click
**Apply**: its text becomes the string for the stage language, and the table shows a column
per language to fill in. Click a cell to select it and again to edit it; an ID can be changed
there too, and its text fields follow. Delete removes the selected row and empties its fields.
With nothing selected on the stage, ID and String add a string without a text field. Fields
can share an ID: they then show the same string. Choosing another **Stage language** shows
that language's strings on the stage. **Import XML…** asks for the **Language of file**, then
for an XLIFF file, and reads it into that language's column (replacing strings with the same
ID and adding new IDs; it can't be undone). Drag a column header's right edge to resize the column; a string cut short
with "…" shows in full when you rest the pointer on it.

The strings are kept beside the document, as legacy 5.5 keeps them: `<language>/<document>_<language>.xml`,
written when the document is saved and read when it is opened. Copy those folders beside
the published SWF.

Published with **automatically at runtime**, the movie loads the player's language (or the
default one) from those files and puts each string into its text field; **via ActionScript
at runtime** leaves that to your code (`Locale.loadLanguageXML`, `Locale.loadString`);
**manually using stage language** publishes the stage text as it is. The `Locale` class
(`mx.lang.Locale` in ActionScript 2.0, `fl.lang.Locale` in 3.0) is SplashCraft's own and is
built into the movie.

## Templates

**File > New > Templates** lists `<settings folder>/Templates/<Category>/<Name>.fla`, one
folder per category, like the legacy `Configuration/Templates`. SplashCraft's own starter
templates (Banners, Screens, Animation, Presentations) are listed too, unless your folder has
a template of the same name in that category.

**File > Save as Template** writes into the same folder. The template's SWF history is
cleared (it warns first, unless that's turned off in Preferences > Warnings).

## Bitmap and video instances

Select a bitmap on the Stage and Properties offers **Edit…** (open its source file in
your system's application for that type of file) and **Swap…** (show another bitmap from
the library).

In the Library, and in a bitmap's right-click menu on the Stage, a bitmap, sound or video
has **Edit with <application>**: its source file opens in the application your system uses
for that type of file (just **Edit** when SplashCraft can't tell which). **Edit with…** asks
which application to use. Both need the item's source file and are greyed without it; when
you save the file in the other application, a bitmap or sound in the library updates. A video instance has **Swap…** (another
video from the library; the dialog, like the Library, previews an embedded video's first
frame) and shows its source: for an embedded video its size, length and
how much video data it holds.

## Timeline shortcuts

- **Alt-click** (Option-click) a layer's eye, padlock or outline column: that layer is shown
  (unlocked, drawn normally) and every other layer hidden (locked, outlined). Alt-click it
  again to show (unlock, draw normally) them all.
- **Alt-drag** selected frames to copy them to where you drop them; the originals stay.
- **Double-click** a frame to select the whole span it's in. A click on a motion tween span
  selects just that frame, as in legacy 5.5; once the whole span is selected, a click inside
  it keeps it selected (moving the playhead), so you can drag the span.

## Sound while the stage plays

**Control > Play** (Enter) plays the edited timeline's sounds as a published movie would:

- An **Event** sound starts when playback reaches its keyframe, even over itself.
- A **Start** sound starts there unless that sound is already playing.
- A **Stop** sound stops that sound.
- A **Stream** sound plays while playback is in its span, from where the playhead is.
- Each plays its *Repeat* count, or loops.
- Stopping playback stops them all. When playback stops by itself at the end, stream sounds
  stop and event sounds play on.
- Sounds inside symbols and on guide layers don't play.
- **Control > Mute Sounds** silences them.

On Linux, SplashCraft plays sound through ALSA's default device. If every movie is silent
(Raspberry Pi OS, for one, sends that device straight to the sound card, which the sound server
holds), install `pipewire-alsa` (or `libasound2-plugins` with PulseAudio). The .deb and .rpm
packages recommend it, so a normal install brings it in; with the AppImage, install it yourself. The snap and Flatpak
need nothing.

## Edit Envelope

Select a keyframe with a sound and click the pencil beside **Effect** in Properties (Edit sound
envelope). The dialog shows the left channel above and the right one below, each with a line for
its volume: the top is full, the bottom silent.

- Pick a ready-made **Effect** (a fade, or from one side to the other), or make your own: click a line
  to add a point, up to eight, and drag it. Drag one out of the dialog to remove it.
- Drag the bars at the ends of the ruler between the channels to play only part of the sound.
- A sound that repeats is shown with its repeats, lighter, and a line after each. The volume lines
  go over all of them, so a fade can last several plays.
- **+** and **−** zoom; the two buttons beside them show the ruler in seconds or in frames.
- **▶** and **■** play and stop the sound as it would be.

The envelope belongs to the keyframe: the same sound can have another elsewhere.

## Timeline buttons

- **Center Frame** (the red playhead button) scrolls the frames so the playhead is in the
  middle.
- **Loop:** playing then repeats only the frames in the dark band in the frame header.
  - The first time, the band covers the 7 frames each side of the playhead.
  - Drag the white handles at its ends to change it.
  - Each document keeps its own band, even while Loop is off.
  - Control ▸ Loop Playback is separate. It repeats the whole timeline when Loop is off.
- **Current Frame, Frame Rate and Elapsed Time:** type a value or drag sideways.
  - A frame past the end goes to the last frame.
  - A time goes to the nearest whole frame.
  - A new frame rate is one undo step ("Modify FLA Document").

## Resizing motion tween spans and moving their keyframes

- **A span's edges:** point at the end (or the start) of a motion tween span: the pointer
  becomes a double arrow. Drag to make the span longer or shorter. The property keyframes
  move with it, in proportion, each to the nearest whole frame. Hold **Shift** to keep them
  where they are (those past the new end go). Next to the span, as in legacy 5.5:
  - A longer span runs over the keyframe beside the edge you drag, and no further. An
    empty keyframe can be taken over completely; one holding something keeps at least one
    frame.
  - A shorter span gives the frames it lets go to an empty keyframe beside it. Otherwise
    the frames let go at the start become a blank keyframe, and at the end the layer's later
    frames move back with it.
- **A property keyframe:** select its frame alone (Cmd/Ctrl-click it, or drag across just
  that cell), then drag it along the span. Dropped on another property keyframe it replaces
  it; dropped on the span's first frame it is removed. Dragged outside the span, or with
  Option/Alt, the frame moves or is copied as frames do.

## Changing objects inside motion tweens

- Move, size, turn or recolour a tweened object and it is keyed at the playhead. With several
  selected, each one's tween gets its own key.
- Properties and the Transform panel show the object as it is **at the playhead**; a value you
  type there is what it will have on that frame.
- A tween animates one kind of **Color Effect**: choosing another takes the first one's keys
  away, and None takes the effect away. Advanced is for the whole tween.
- At a tween's first frame only its start moves: later keyframes stay where they are on the
  stage. To move the whole tween, select its motion path and drag that.
- **Insert > Motion Tween** with frames of several layers selected makes a tween on each layer,
  as one Undo step.
- A **text field** can be tweened as it is, without making it a symbol. It can be moved, turned,
  scaled and given filters, but not colour effects or 3D.
- A tween holds one object, so nothing can be **drawn** on its span; use another layer.
  **Paste** asks whether the copied object or text field takes the tween's object's place, and
  puts it there at the playhead; the motion stays.
- **Insert Keyframe** keys every property at the playhead and doesn't cut the tween. **Clear
  Keyframe** removes the keys there; on the span's first frame it joins the span to the one
  before. **Insert** and **Remove Frames** move the later keys along.

## Motion tween settings

Select a motion tween's span on the Timeline and Properties shows **Motion Tween** with its
settings (no frame label or sound, as in legacy 5.5):

- The instance's name, beside the title (greyed for a graphic), and **Ease**.
- **Rotation**: how many whole turns plus how many degrees the instance turns over the span,
  and the **Direction** (none, CW or CCW). Typing a count or angle with Direction none turns
  clockwise; choosing none removes the turn.
- **Orient to path**.
- **Path**: X and Y place the top-left corner of the path of the instance's transformation
  point on the Stage (the whole tween moves); W and H, in whole pixels, stretch the path,
  together when the chain is locked. A tween that doesn't move shows 1 × 1, greyed.
- **Sync graphic symbols**.

## Motion Editor

Select a motion tween (its span or its instance) and open the bottom dock's **Motion Editor**:

- One row per property, grouped as **Basic motion**, **Transformation**, **Color Effect**,
  **Filters** and **Eases**. X and Y show where the instance is on the Stage.
- Each row has its value at the playhead (type or drag to key it there), a checkbox that
  turns its ease on or off, its Ease menu, the previous / add or remove / next keyframe
  buttons and its graph. A group's checkbox and menu set all its rows; **Reset Values**
  (the curled arrow) leaves each of its properties only its first keyframe.
- Color Effect's **+** chooses the effect (Alpha, Brightness, Tint or Advanced Color; one at
  a time) and **−** removes it. Filters' **+** adds a filter and **−** removes one. Scale X/Y
  and a filter's Blur X/Y have a link button to change both together.
- Click a property's name to draw its graph larger (the **Expanded graph size**). On a graph,
  click to move the playhead; drag a keyframe up or down to change its value, or left or
  right to move it to another frame (X and Y move together). Right-click a keyframe for
  Remove Keyframe, Roving and Corner point / Smooth point / Smooth or Linear left / Smooth or
  Linear right; right-click elsewhere for Reset Property, Reverse Keyframes, Copy Curve and
  Paste Curve. A selected keyframe shows its curve handles (green dots) on every graph but X
  and Y (their path's handles are edited on the Stage): drag one to reshape the curve; with
  handles on both sides they stay in line. A keyframe added between two keyframes of a curve
  keeps the curve's shape. X and Y get and lose their keyframes and handles together.
- The bottom bar: play and step buttons, Loop, the current frame and **Elapsed Time** (type
  or drag either), **Center Frame** (the playhead to the middle of the graphs), **Graph
  size**, **Expanded graph size**, **Viewable frames** and a scroll bar for the frames shown.

## The Test Movie window

The window that Control > Test Movie opens has the legacy player's menus:

- **File**: New…, Open…, Open Recent, Close All and Save All act on the documents (the main
  window comes to the front); **Close** closes the movie. Save, Save As, Print and Send are
  greyed, as in legacy 5.5, and so is the whole **Edit** menu. **Help** opens this guide.
- **View**:
  - **Zoom In** / **Zoom Out** double or halve the size. **100%** and **Show All** fit the
    movie to the window again.
  - Drag with the middle button, or with Space held, to move a zoomed-in view.
- **Bandwidth Profiler** (Ctrl+B) opens a pane above the movie:
  - On the left: its size, frame rate, length, preload time and the current frame's bytes.
  - On the right: a bar for each frame against the download's bytes per frame (the red line).
  - **Streaming Graph** and **Frame By Frame Graph** shade the bars differently.
- **Simulate Download** (Ctrl+Enter):
  - Starts the movie again and lets it have its bytes only at the rate of the chosen
    **Download Settings** entry.
  - Playing waits at a frame whose data hasn't arrived, and the profiler shows what has
    loaded.
  - **Customize...** edits the eight entries.
- **Quality**: Low, Medium or High.
- **Show Redraw Regions** (Ctrl+E, also on the right-click menu) outlines in red what the
  player redraws each frame, as the legacy player does:
  - Each thing that moved or changed gets a box around where it was and where it is now.
  - Boxes that overlap join into one.
  - Old outlines stay until something is drawn over them, so a moving object leaves a trail.
  - Each new Test Movie window starts with it off. Turning it off clears the outlines.
- **Control**:
  - **Play/Stop** (Enter), **Rewind** (Shift+,), **Step Forward/Backward One Frame** (. and ,).
  - **Loop**: off stops the movie on its last frame.
  - **Disable Keyboard Shortcuts** sends those keys to the movie instead.
- **Debug**:
  - **List Objects** (Ctrl+L) prints the display list in the Output panel, in the legacy
    format.
  - **List Variables** (Ctrl+Alt+V) prints ActionScript 1/2 variables, clips, buttons and
    text fields there. An ActionScript 3.0 movie lists only `$version`.
- **Right-click on the movie**: the legacy player's menu. What it holds depends on what is
  under the pointer:
  - Usually: zoom, quality, play, loop, rewind, forward, back, Show Redraw Regions. A movie
    with one frame has no play, loop, rewind, forward or back.
  - Over a selectable text field: Cut, Copy, Paste, Delete and Select All, enabled as they
    apply (Paste once the movie has copied something).
  - A movie's own items (`ContextMenu`) come first. With `hideBuiltInItems()` only they
    show, then Show Redraw Regions.

What the movie does outside itself:

- **Loading:** `loadMovie`, `loadVariables`, `LoadVars`, `XML.load`, `Loader`, `URLLoader`,
  sounds and external video (FLVPlayback) read their files relative to the published SWF's
  folder, as the legacy player does. A document that has never been saved has no folder,
  so its relative loads fail.
- **Video codecs:** external video plays when it is an FLV in Sorenson H.263, On2 VP6 or Screen
  Video. H.264 video (MP4, M4V, F4V, MOV, 3GP, or an FLV holding H.264) shows nothing in Test
  Movie: SplashCraft has no H.264 decoder yet. The published SWF plays it in a player that
  has one; test such movies there.
- **The network:** web addresses (`http://` and `https://`) load too, and `Socket` and
  `XMLSocket` connect to any server, with no policy file asked for. As in the legacy player,
  the movie runs as a trusted local movie (`Security.sandboxType` is `localTrusted`).
  - A server's error status (a 404, say) gives the movie `httpStatus` with that status, then
    `ioError` (`Error #2032: Stream Error.`). `URLLoader.data` keeps what the server sent.
  - A server that can't be reached gives status 0.
  - Either way Output shows `Error opening URL '…'`, as the legacy debug player does.
  - In the browser version sockets can't connect.
- **getURL / navigateToURL** open the page in your browser.
- **File dialogs:** `FileReference.browse()` opens SplashCraft's file dialog, titled "Select
  file to upload by localhost" as the legacy player's, in the SWF's folder. It lists only the
  files the movie's filters allow, all filters at once. The movie then gets the file's name,
  size and contents (`load()`). `FileReferenceList.browse()` lets you pick several files
  (Ctrl- or Shift-click). `save()` asks where to save, offering the movie's name, and writes
  the file there. A second dialog while one is open fails with error 2041, as in the legacy
  player.
- **Full screen:** the legacy Test Movie has none: `stage.displayState` reads null, setting it
  does nothing and `allowsFullScreen` is false. SplashCraft's does the same.
- **Errors in Output:** the movie runs as the legacy authoring player's debug version.
  - An uncaught ActionScript 3.0 error prints its message and stack, for example
    `TypeError: Error #1009: …` and `at Movie_fla::MainTimeline/frame1()`. With
    **Permit debugging** (Publish Settings) each line also shows the script and line number.
  - An error event nothing listens to prints `Error #2044: Unhandled ioError:. text=…`.
  - In ActionScript 1/2 a failed load prints `Error opening URL '…'`.
- **A script that doesn't end** doesn't stop SplashCraft: the movie's picture stays as it was
  and its traces go on arriving. After 2 seconds the movie offers **Stop Scripts**. Without it
  a script ends at **Script time limit** (Publish Settings, 15 seconds unless changed): in
  ActionScript 3.0 with error #1502, which the script can catch, and, if it goes on for as
  long again, with error #1503. The scripts of an ActionScript 1/2 movie stay off from then
  on. The Output panel keeps the latest of very long output.
- **Keys** go to the movie as long as no field has them. In a tab, the document behind the
  movie isn't edited by them; the keys for files, publishing and panels still work. Input
  methods work in the movie's text fields.
- **System services:** device fonts (`_sans`, `_serif`, `_typewriter`, and fonts named
  but not embedded) use your system's fonts. The pointer turns into a hand over buttons and
  an I-beam over text fields. What the movie copies goes to the system clipboard, and Paste
  in a text field reads from it.

SplashCraft keeps the profiler, graph and download settings in `test-movie.json`. Not
available: the debugger and remote debugging, Print, and the player's Settings dialogs.

### Testing one scene

**Control > Test Scene** (Ctrl+Alt+Enter) publishes the scene you are in alone and plays it in the
same window. Its SWF is written beside the document's, named after both:
`movie_Scene 2.swf`. Code that goes to another scene finds none there.

## Custom anti-alias

For a text field, Properties ▸ Anti-alias ▸ **Custom anti-alias** opens **Custom
Anti-Aliasing**: **Thickness** (−200 to 200) and **Sharpness** (−400 to 400), with the inside
and outside cutoffs ActionScript would use for them. OK sets them; Cancel leaves the field
as it was. The numbers stay with the field if you pick another mode, and are used again
next time.

On the Stage, text set to **Bitmap text (no anti-alias)** is drawn without smoothing, on the
Stage's pixels: zoomed in, each of those pixels shows as a block, as the player will show
it. **Anti-alias for readability** and **Custom anti-alias** are drawn as legacy 5.5 draws
them: readability a little lighter and crisper than **Anti-alias for animation**, custom
thicker or thinner with Thickness and crisper or softer with Sharpness. **Use device fonts**
is drawn like animation text.

## Bone settings

With the Selection tool, click an armature's instance to show its bones, then click a bone:
Properties shows **IK Bone**. Type a new name in its name field. The four arrows select the
previous or next bone from the same joint, the first bone from this bone's end, or the bone
it hangs from; an arrow is greyed when there's no such bone.

Dragging an armature's instance with the Selection tool poses the armature: the joints from
that instance up to the root turn to bring the point you hold to the pointer. As in legacy
5.5:

- **Shift-drag** turns one joint only, with everything below it moving as one piece. It is
  the instance's own joint, or for an instance at the end of the armature its parent's
  joint. Shift-dragging the root's instance turns the whole armature about the root.
  In a shape armature the bone you press turns alone and points at the pointer.
- **Command-drag** (Control on Windows and Linux) moves the instance alone, its joint with it.
  The bones to and from that joint follow, and the other instances stay where they are.

In a shape armature, press on or close to a bone (within a tenth of its length) to pose it.
Further away, the shape is only selected.

Frames added to or removed from an armature's span move its poses along, and dragging the
span's end spreads them. Insert Keyframe adds a pose. Nothing can be drawn or pasted on an
armature's layer, and its parts can't be grouped or duplicated. Convert to Symbol, Break Apart and
Distribute to Layers turn the whole armature into plain instances as they stand at the playhead.
To copy an armature, copy all of its parts and paste: it goes on a new layer, with bones of its
own. Duplicate Layers does the same. A shape armature can be moved, but not turned or scaled.

Click an armature's span in the Timeline for **IK Armature**: its name, ease, type, style and
springs. Renaming the armature there doesn't rename its layer, nor the other way round. A
name has no spaces, doesn't start with a digit and isn't an ActionScript keyword; anything
else (an empty name too) brings an alert and the old name back.

## Motion Presets

The Motion Presets panel lists:

- **Default Presets**: the `.xml` files in `<settings folder>/Motion Presets` (subfolders
  allowed), copied from the legacy `Configuration/Motion Presets`. Without any, SplashCraft's 20
  built-in presets are listed instead.
- **Custom Presets**: `<settings folder>/Motion Presets/Custom Presets`, where *Save
  selection as preset* writes. Copy the custom presets from the legacy per-user `Motion
  Presets/Custom Presets` folder to keep them.

The preview at the top plays the selected preset's SWF: a `.swf` file with the preset's name
next to its `.xml` (the legacy default presets come with one; put one next to a custom preset
to give it a preview). The movie loops, fitted into the preview. Without one it says *Preview
not available*, except for SplashCraft's built-in presets, which show a box following the
motion.

The search box below the preview works like the Library's. It finds presets and folders
whose own name contains what you type (case doesn't matter) and lists them without their
folders. Click × to clear it; the selected preset stays selected and its folder opens. The
buttons at the bottom are Save selection as preset, New Folder (not while searching), Delete
and Apply. New Folder (also in the panel menu) makes *untitled folder 1* (or the next free
number) in the selected custom folder, or in Custom Presets, and selects its name: type a
new one and press Enter, or press Escape to keep it. Remove (the trash button, or the panel
menu) asks first, as it deletes the preset or folder from your computer: Delete removes it,
Cancel keeps it.

## Publish Settings

**File > Publish Settings** (Ctrl+Shift+F12) says what **File > Publish** (Shift+F12) writes. Tick the
formats on the left; click a format's name to see its settings on the right. At the top are the
profile, the player version the movie is for and its script version. **Publish** in the dialog
publishes with what it shows, **OK** keeps the settings in the document.

Each format has its **Output file**: a name, which may have a path, relative to the document's
folder; the folder button picks one. Clear it to go back to the document's own name.

- **SWF**:
  - **JPEG Quality** is for the bitmaps that have none of their own; **Enable JPEG deblocking**
    smooths the blocks of low qualities.
  - **Audio stream** and **Audio event** are the compression of the sounds set to Default in
    Sound Properties; **Override sound settings** uses it for every sound. **Export device
    sounds** puts a sound's device version in its place.
  - **Compress movie**, **Include hidden layers** and **Include XMP metadata** (the button beside it
    opens File Info).
  - **Generate size report** writes what takes up the space as a text file. **Omit trace statements**
    leaves `trace` out, **Permit debugging** puts in script and line names, **Protect from import**
    keeps other programs from importing the SWF, with a password if you give one.
  - **Script time limit** is how many seconds a script may run before the player asks.
    **Local playback security** is whether a movie played from a disk may read files or use the
    network.
- **SWC**: see [Publishing a SWC](#publishing-a-swc).
- **HTML**: the [template](#html-templates), the movie's size in the page (**Match Movie**, pixels or
  percent), whether it starts paused, loops and has a menu, and its quality, window mode, scale
  and alignment.
- **GIF**, **JPEG** and **PNG**: the size (**Match movie**, or your own) and the format's own
  settings. Which frame they show is under
  [Which frames the published images show](#which-frames-the-published-images-show).

## Publish profiles

The gear next to **Profile** in **File > Publish Settings** creates, duplicates, renames and
deletes profiles, and **Import profile…** / **Export profile…** read and write a profile as an
`.xml` file, the same file the legacy application writes, so profiles move between the two.
Both start in `<settings folder>/Publish Profiles`. Importing a profile whose name is taken asks
whether to replace that profile; otherwise it is added. Either way it becomes current.

## HTML templates

**Publish Settings > HTML** lists the templates in `<settings folder>/HTML` (the legacy
`Configuration/HTML`) together with SplashCraft's own: *Ruffle*, *Ruffle Full Window*,
*Ruffle Self-hosted* and *Ruffle Object Markup*, which play the movie in the browser with
[Ruffle](https://ruffle.rs). A document naming a template that isn't there gets *Ruffle*.

The legacy templates with **Detect Player Version** also need the legacy `Configuration/Detection`
folder, copied to `<settings folder>/Detection` (next to `HTML`, not inside it).

**Info...** beside the template shows its name, description and file name. With **Detect
Player Version** on, the version's minor and revision numbers can be edited; as in legacy 5.5
the edit is saved with the document, but the page still uses the version the `Detection`
folder lists for the movie's player.

**Show warning message**: when the template has an image tag (*Image Map*) and no GIF, JPEG or
PNG format is ticked, Publish says so; the page is written all the same, naming the GIF.

## Actions panel and Code Snippets

- **Actions panel**: SplashCraft has its own toolbox, code hints and keyword colouring. The
  legacy `Configuration/ActionsPanel` folder, copied to `<settings folder>/ActionsPanel`, replaces
  them (`ActionScript_1_2/ActionsPanel.xml`, `ActionScript_3/ActionsPanel_3.xml`,
  `AsColorSyntax.xml`, `ActionScript_3/ASColorSyntax_3.xml`).
- **ASM** (beside Check Syntax): the script as bytecode, in a new Scripts panel tab; see
  [Compile to Assembly](#compile-to-assembly).
- **Script Assist** (the button beside Code Snippets): the script becomes a list of
  statements; click one to edit it in the form above. Add actions with **+** or by
  double-clicking the toolbox; **−** deletes the selected statement (a block with what is in
  it), ▲ / ▼ move it, into and out of blocks. goto, if / else if / else, trace, getURL,
  loadMovie, setProperty, comments, var, set variable, function, return, function calls, on
  and onClipEvent have forms of their own; other actions get a field per parameter, and any
  other statement is an expression. An unticked **Expression** box means the field is a
  quoted string. Editing through Script Assist writes the whole script again, a statement a
  line, indented with tabs.
- **Esc shortcut keys**: press Escape, then an action's two-letter code, to insert it: Esc G P
  gives `gotoAndPlay();`, Esc S T `stop();`, Esc T R `trace();`, Esc I F an `if` block. The
  panel menu's **Esc Shortcut Keys** shows each action's code in the toolbox
  (`play [Esc-pl]`); the keys work either way.
- **Reload Code Hints** (panel menu): reads the `ActionsPanel` files in the settings folder
  again (code hints, the toolbox, the colour lists), so changes to them apply without a
  restart.
- **Editing the script**: these commands are in the right-click menu and on the keys below.
  - **Balance Braces** (Ctrl+'): selects what is inside the nearest `()`, `[]` or `{}`
    around the selection. Press it again to move out one pair.
  - **Indent** (Ctrl+]) and **Outdent** (Ctrl+[): add or remove a tab on each line the
    selection touches.
  - **Comments**: *Apply // Comment* comments out the lines, *Apply /\* \*/ Comment* wraps
    the selection, and *Remove Comment* takes either away.
  - **Code Collapse**: *Collapse Between Braces* (Ctrl+Shift+'), *Collapse Selection*
    (Ctrl+Shift+C), *Collapse Outside Selection* (Ctrl+Alt+C), *Expand Selection*
    (Ctrl+Shift+X), *Expand All* (Ctrl+Alt+X). Three of these are also toolbar buttons.
    Collapsed code shows as a grey box with its first few characters, and its lines drop
    out of the line numbers. Click the ▶ beside it to expand it. Typing next to the box
    keeps the code; deleting the box deletes the code in it.
  - **Help** on its toolbar, and **View Help** in the right-click menu, open this section.
- **Output panel**: its right-click menu collapses and expands lines as Code Collapse does; new
  output comes after what is collapsed.
- **Code Snippets**: `<settings folder>/CodeSnippets/CodeSnippets.xml`, from the legacy per-user
  `Configuration/CodeSnippets`. Without it the panel is empty. Select a snippet, then **Add to
  current frame** (the + button, or double-click it) or **Copy to clipboard**. Rest the
  pointer on the selected snippet for its **ⓘ** (description) and **{}** (code) buttons: they
  open a pop-up beside it, the code with **Insert**. The Options
  (gear) menu:
  - **Create New Code Snippet**: a title, a description and the code (**Auto-fill** takes
    the code selected in the Actions panel). Tick *Automatically replace
    instance_name_here* for code that needs an instance selected on the Stage. New snippets
    go in a **Custom** category at the top.
  - **Edit Code Snippets XML** opens the file in the script editor. The panel reads it
    again by itself when it was changed and saved, there or in another program; **Refresh**
    does so at once.
  - **Delete Code Snippet** deletes the selected snippet, or a whole category.
  - **Reset to Default XML** puts back the file as it was before the panel first changed it
    (kept as `CodeSnippets.default.xml` beside it; copy legacy 5.5's
    `First Run/CodeSnippets/CodeSnippets.xml` there to reset to that).
  - **Import Code Snippets XML** adds the categories of another snippets file at the end (a
    category already there is added again, not merged); **Export Code Snippets XML** saves a
    copy of the file.

## Project panel

Window > Project (or File > New > Project) manages projects: a project is a folder whose
files the panel shows as a tree, with **Recent Files** first. Each FLA has a checkbox: ticked
files are the *publish list*, which Options > **Publish Project** publishes (files that are
missing are listed at the end). The *default
document* (a star on its icon) is what **Test Project** tests; right-click an FLA for
*Make Default Document*, Test Movie, Publish Movie and the publish list. The buttons at the
bottom pin a folder as the tree's top, make a folder, a file (FLA, ActionScript, JSFL, XML
or text) or a class, and delete the selected file.

- **Projects** menu: *New Project* (a root folder, optionally a default document and an
  empty `AuthortimeSharedAssets.fla` for shared symbols), *Open Project* (a folder that holds
  a project), *Quick Project* (the open document's folder, with it as the default).
  Another editor's `.project` already in the folder is kept; Rename Project changes only the
  name in it. A project whose folder was moved asks where it is now: choose it in the menu.
- **Create Class** writes a class from a template into the classes folder (Options > Project
  Properties > *Save classes in*; the project folder when empty). That folder has a row of
  its own in the tree, which Panel Preferences > *Show classes folder* hides. *Bind class to library
  symbol* also makes (or uses the selected) movie clip in the open document, exported for
  ActionScript with the class as its linkage. Scripts and text files open in the script
  editor (see *Preferences*), other files as the Files panel opens them.
- **Class templates**: `<settings folder>/ActionScript 3.0/Templates/` (`standardClass_as3.as`,
  `boundClass_as3.as`, `standardClass_as2.as`, `boundClass_as2.as`), copied from the legacy
  per-user `Configuration/ActionScript 3.0/Templates`; without them the built-in ones are used.
  Project Properties can point a project at other template files.
- **Project Properties > Paths** (ActionScript 3.0 projects): the *Flex SDK* folder and three
  lists of folders: *Source* (ActionScript files), *Library* (SWC files or their folders)
  and *External Library* (SWCs used as runtime shared libraries). Add a row with **+** and
  type in it, or browse to a folder (or a SWC file); move rows with the arrows. Source and
  Library are saved in the project's `.actionScriptProperties`, as legacy 5.5 saves them.
  Legacy 5.5 forgets Flex SDK and External Library when its panel closes; SplashCraft keeps
  them in the project's settings file. As in legacy 5.5, the paths don't change what
  Publish or Test Movie build.
- **Files**: a project keeps its settings in `.settings/com.adobe.flexbuilder.flashbridge.prefs`
  in its folder (with `.project` and `.actionScriptProperties`), and the panel its list of
  projects in `<settings folder>/Project/Project Preferences.xml`. Both are the legacy formats,
  so projects made by either open in the other.

## Files panel

Window > Files browses the file system a folder at a time. Type a folder in the path field
and press Enter (`~` is your home folder), or use Back, Up and **Home**. The type menu shows
only FLA documents, SWF movies, images, sounds, video, scripts, text and Markdown, or all
media. The filter matches part of a name, or a pattern with `*` and `?` (several patterns
separated by `;`, such as `*.png;*.jpg`). Folders are always listed. Tick **Hidden** to show
files whose names start with a dot.

Double-click a folder to open it. Double-clicking a file opens it by its type:

- FLA and XFL documents open in SplashCraft.
- Scripts (`.as`, `.asc`, `.jsfl`) and text files (`.txt`, `.md`, `.xml`, …) open in the
  script editor.
- Images, sounds and video open in the programs set in Edit > Preferences, or in the
  system's program for them when none is set.
- Anything else (SWFs included) opens in the system's program for it. A SWF's right-click
  menu has **Show SWF Contents**, which lists its parts in the
  [SWF Contents](#swf-contents) panel.

The buttons and the right-click menu make a folder or a file (a new script or text file
opens), rename, delete (folders with everything in them; this can't be undone), copy a
path, and show a folder in the file manager.

A file's right-click menu also imports it into the open document, as File > Import does:
images (PNG, JPEG, GIF, BMP, TIFF, SVG) with **Import to Stage** or **Import to Library**, sounds (WAV,
AIFF, MP3, Sun AU; PCM, float, μ-law, A-law and IMA or Microsoft ADPCM, not GSM or MACE) with
**Import to Library**, and video (FLV, F4V, MP4, MOV…) with **Import Video…** (the video
wizard first). An FLA has **Open as External Library**. The import items need an open
document.

Pictures, sounds, FLV video and FLAs can also be dragged from the Files panel onto the
stage: a picture is imported to the stage centred where it drops, a sound is imported into
the library and put on the current keyframe (as dropping a library sound does), an FLV goes
through the Video Import choices, and an FLA opens. A drop is one step in History, so one
Undo takes it back.

## Scripts panel

Window > Scripts edits ActionScript 3.0 and 2.0, Server-Side ActionScript (`.asc`), JSFL,
bytecode assembly (`.avm1`, `.avm2`, see [Compile to Assembly](#compile-to-assembly)),
Markdown and plain text, each open file in a tab. ActionScript is coloured as in the Actions
panel and checked as you type, using the same parsers as publishing. Errors are underlined,
their line numbers turn red, and they are listed below the text; click one to go to it. An
`.as` file is ActionScript 3.0 when it starts with `package`, else 2.0. The language menu
changes that for the file.

File > Open opens script files here too: `.as`, `.asc`, `.jsfl`, `.avm1` and `.avm2` (listed
in the Open dialog's types), and `.js` and `.txt` files chosen with All Files. They join
Open Recent. Opening a `.swf`, `.swc` or `.abc` file from the Scripts panel's **Open…** shows
its scripts as assembly in a new tab.

- On the left, **Recent Files** lists the files opened here. Below it, **Methods** lists the
  foreground file's functions (getters and setters as `get x` / `set x`, and AS2's
  `btn.onRelease = function` too); for Markdown it lists the headings instead. Each list has
  a filter. The button beside Methods switches between file order (1–9) and alphabetical
  order (A–Z). Click a method to go to it.
- **New** makes an ActionScript 3.0 file or class, an ActionScript 2.0, Server-Side
  ActionScript, JSFL, Markdown or text file. File > New's ActionScript File, ActionScript
  3.0 Class / Interface, ActionScript Communication File and JSFL File open here too.
- While editing: Ctrl+S saves, Ctrl+Shift+S saves as, Ctrl+F finds and replaces, Ctrl+G goes
  to a line, and Ctrl+W closes the tab. A new line keeps the indentation of the one above it.
  Balance Braces, Indent/Outdent, the comment commands and Code Collapse work as in the
  Actions panel, from their keys and the right-click menu. Code Collapse isn't offered in
  Markdown and text files.
- The toolbar's **Show Code Hint** (or Ctrl+Space) works in ActionScript 3.0 and 2.0 files,
  as in the Actions panel. Typing `.` or `(` brings a hint up too, as Preferences >
  ActionScript's Code hints says. Beside it are **Collapse between braces**, **Collapse
  selection** and **Expand all**.
- Right-click a tab for **New**, **Open…**, **Close**, **Close All**, **Close Other Files**,
  **Save**, **Save As…** and **Save All**. Close All and Close Other Files ask about each
  file with unsaved changes in turn; Cancel stops there.
- The **+** button (ActionScript 3.0 and 2.0 files) adds an item from the Actions panel's
  toolbox at the cursor. Esc shortcut keys work as in the Actions panel: Esc, then two
  letters (Esc G P adds `gotoAndPlay();`).
- A JSFL file's right-click menu has **Run Script**, as the toolbar's **▶ Run Script**.
- The **☰** menu: **Close All**, **Close Other Files**, **Save All**, **Revert** (back to the
  saved file, once confirmed), **Import Script…** (a file's text at the cursor), **Indent
  Code**, **Outdent Code**, **Balance Braces**, **Auto Format** (ActionScript files;
  Ctrl+Shift+F), **Esc Shortcut Keys** (shows each item's keys in the + menu), **Hidden
  Characters** (Ctrl+Shift+8), **Line Numbers** (Ctrl+Shift+L) and **Word Wrap**
  (Ctrl+Shift+W). The view settings apply to every tab and are kept between sessions.
- Files keep their encoding (UTF-8, UTF-8 with a byte-order mark, UTF-16, or Latin-1) and
  Windows line endings; the CR ones of old Mac files become LF, which alone doesn't count
  as a change. A file changed by another program is reloaded unless it has unsaved
  changes here; in that case a bar offers *Reload* or *Keep Mine*. Quitting asks about
  unsaved scripts.

## Compile to Assembly

**Compile to Assembly** shows the bytecode a script compiles to, in a new Scripts panel tab:
`.avm1` for ActionScript 1.0 and 2.0, `.avm2` for ActionScript 3.0. Each line of the script
appears as a comment (`; 3: trace("hi");`) above the instructions made from it.

- In the **Actions panel**, the **ASM** button beside Check Syntax (and *Compile to
  Assembly* in the panel's menu) compiles the document and lists the script shown: the
  frame's or the button's or clip's code as it is published. For ActionScript 3.0 the listing
  is the frame's whole timeline class (its frame functions are `frame1`, `frame2`…), with
  the frame scripts of every layer joined in layer order as the compiler sees them.
- In the **Scripts panel**, the **Compile to Assembly** button beside Check Syntax compiles
  the ActionScript file shown, as edited, with the open document's settings and class path
  (with defaults when no document of that ActionScript version is open). A class file lists
  its class; a file without a class is compiled as a frame script.
- If the script has errors, they are listed in Compiler Errors and no tab opens.
- The listing is the code as published. ActionScript 3.0 debug instructions (`debugline`,
  `debugfile`) are left out unless the document's *Permit debugging* is on.
- An assembly tab is checked as you type, by assembling it: an error is underlined on its
  line.
- **Test Assembly** (the Scripts panel's button for `.avm1` and `.avm2` files, in place of
  Compile to Assembly) assembles the text and plays the movie in Test Movie. The code goes
  back where it came from, as the listing's `.movie` line says:
  - `.movie document`: the open document, published as Publish would. Compile to Assembly
    from the Actions panel writes this line. Only the blocks in the listing change.
  - `.movie document file="…"`: the open document (or a new one, if no open document has
    the file's ActionScript version), with that script file compiled into it, as edited in
    the Scripts panel or else as saved.
  - `.movie swf="…"`: that SWF file (or one of its name beside the listing). Opening a SWF in
    the Scripts panel writes this line.
  - With no `.movie` line, a new movie is made from the `.swf` line (stage size, frame rate,
    frame count, background). That works for the main timeline's frame scripts (`.avm1`)
    and for whole ABC blocks (`.avm2`; `.symbol id=0 class="Main"` names the document
    class). Blocks for buttons, clip events, `#initclip` or symbols need the movie they came
    from.
  If the text has an error, the status bar names its line.
- **Save SWF…** (beside Test Assembly) assembles the same way and saves the movie as a SWF
  file, in the folder you choose.
- **Decompile** (on `.avm1` tabs) turns the ActionScript 1.0 and 2.0 bytecode back into
  ActionScript 1.0 source, in a new tab (`NAME.decompiled.as`). Each block comes under a
  comment saying where it was (`// .doaction sprite=5 frame=2`). `#initclip` code is shown
  between `#initclip` and `#endinitclip`, and button and clip handlers as `on (release)` and
  `onClipEvent (load)`. An ActionScript 2.0 class comes out as its class file
  (`dynamic class a.b.C extends D implements I { … }`), with its constructor, methods,
  static methods, getters and setters (`function get x()`), the initial values of its
  variables, and typed `catch (e:Error)` clauses. Types are lost, so the class is `dynamic`
  and its members are written `this.x`. An interface comes back empty (`interface I {}`),
  since its methods leave no code. A local
  variable the compiler kept in a register gets a made-up name (`local3`, `local4h`). The
  names are chosen so that the source compiles back to the same register numbers. Code that
  doesn't follow the compiler's patterns is left as a comment saying why. Its bytecode is
  still in the listing. Source that SplashCraft or the legacy authoring tool compiled
  usually comes back to the same bytecode when compiled again: frame code as ActionScript
  1.0, classes as ActionScript 2.0 class files. A jump into another scene comes back as
  `gotoAndPlay("Scene 2", n)`. The movie doesn't keep scene names, so they come from the
  `.scene` lines Compile to Assembly writes. Without them the scene is named by its first
  frame (`"Scene at frame 14"`): rename it to the real scene before compiling.
- **Decompile** on `.avm2` tabs turns ActionScript 3.0 bytecode back into ActionScript 3.0
  source, in a new tab. Each script becomes the file it came from, under a line naming its
  place on a source path (`// ---- fl/video/UIManager.as`). That file holds its package, the
  imports, `use namespace` lines and the class or interface. A class keeps its attributes
  (`dynamic`, `final`), `extends` and `implements`, constants and variables with their
  initial values, and the constructor with its `super(…)` call. Its methods keep
  `override`, `static` and their namespace (`public`, `protected`, `mx_internal`), and
  getters and setters stay as `function get x()`. Parameters keep their types and
  default values. They have their names when the movie has them (a debug build), and
  otherwise `param1`, `param2`. Local variables are typed and declared where they are
  first set (`var local3:int = 0;`). The decompiler also reads loops (`for`, `for … in`,
  `for each`, `while`, `do`), `switch`, `try`/`catch`/`finally` (with `return` inside
  them), conditional expressions, `&&` and `||`, nested functions, `with`, E4X (`x.@a`,
  `x..b`, `x.(@a == b)`, `default xml namespace`), regular expressions and `Vector.<T>`. Source that
  SplashCraft or the legacy authoring tool compiled almost always compiles back to the same
  bytecode, method for method. A method the decompiler can't read keeps its signature, with a
  comment saying why and `throw new Error("not decompiled")` as its body.
  Code from other compilers (Flex, Haxe) and from obfuscators is read too, though it seldom
  compiles back to the same bytecode, and some of it needs a correction before it compiles.
  Names that ActionScript can't have are changed: other characters are written as `_` and
  their code (`-k` is `_2Dk`), and a reserved word gets a `_` (`as_`). A name that two
  packages have is written with its package (`flash.geom.Transform`). An `[Embed]` tag
  becomes a comment, since the embedded file is in the movie.

**The command line.** `splashcraft-cli disasm MOVIE.swf` writes a SWF's (or SWC's or ABC file's)
scripts as `MOVIE.avm1` or `MOVIE.avm2`, with the source lines from a `.swd` file beside it
or from the `.as` files an ActionScript 3.0 debug build names. `--pool` lists the ABC
constant pools, so the bytes come back exactly; `--strip-debug` leaves out debug
instructions. `splashcraft-cli asm FILE.avm1` (or `.avm2`) writes `FILE.swf`: the code put back into
the movie the `.movie` line names, into the one `--into` names (a `.swf`, or a `.fla`
document, which is published first), or else into a new movie. `-o` names the output.
`--raw` writes each block's bytecode alone instead (`FILE.N.bin`, `FILE.abc`).
`splashcraft-cli decompile MOVIE.swf` (or `FILE.avm1`) writes `MOVIE.decompiled.as`, the
ActionScript 1.0 source Decompile shows (`-o -` prints it). For a movie with ActionScript 3.0
code (or a SWC, an ABC file or an `.avm2` listing) it writes the folder `MOVIE.decompiled`,
a source path holding a file for each script in its package's folder, ready to compile again.
`-o` names the folder, and `-o -` prints every file.

**The format.** Comments start with `;`. A block in the movie keeps its place by its
settings (`.doaction sprite=5 frame=2`, `.button id=3 condition=0x0008`, `.clipevent …
depth=1 events=…`), and an ABC block by its order (or `block=N`); a listing can leave out
blocks, which then stay as they were. An ActionScript 3.0 listing of one class is part of
its block (`part=true`): the methods and classes it lists replace the block's own of the
same numbers. In `.avm1`, each block starts with a directive
(`.doaction frame=1`, `.initaction sprite=5`, `.button id=3 condition=0x8`, `.clipevent
…`) and ends with `.end`; actions are named as in the SWF format (`Push`, `GetVariable`,
`DefineFunction2 "f" (r1:"x") regs=3 flags=… {` … `}`), jumps go to labels (`L1:`), and
`c:3 "name"` is constant 3 with its text shown. In `.avm2`, `.abc` … `.endabc` holds one
ABC block: `.method`, `.class`, `.script` and `.body` sections, constants written out
(`QName(PackageNamespace("flash.display"), "MovieClip")`), and branches to labels.
Anything SplashCraft can't write in a readable form is kept as `hex(…)`, so a listing
always assembles back to the same bytecode.

When you write assembly yourself:

- Action and instruction names can be written in any case (`push`, `PUSH`, `getlocal0`,
  `GetLocal0`).
- In `.avm1`, `c:"name"` pushes the constant pool entry for that text. You don't need to
  count entries. If the string isn't in the `ConstantPool` before it, it is added there.
  If there is no `ConstantPool`, one is made at the start of the block. (`cw:"name"` does
  the same with the two-byte form.) A plain `"name"` is still a string pushed as it is.

### Macros

Both `.avm1` and `.avm2` listings can use macros. They are expanded before the listing is
assembled, so Test Assembly, Save SWF, `splashcraft-cli asm` and the check while you type all see
the result.

```
.define GREETING "hello"
.macro say what, times=1
  .rept %times, k
    Push c:%what
    Trace
  .endr
.endm
.doaction frame=1
  say %GREETING, 2
  say "bye"
.end
```

- `.macro NAME a, b=default` … `.endm` defines a macro. A line that starts with its name
  (`NAME x, y`) is replaced by its lines, with `%a` and `%b` replaced by the arguments as
  written. An argument left out takes its default. `%%loop` is a label of its own in each
  use of the macro, so a macro can jump without its labels clashing.
- `.define NAME text` and `.undef NAME`: `%NAME` stands for the text.
- `%(expression)` is replaced by the value of the expression: a number, or a quoted
  string.
- `.if expression`, `.elif expression`, `.else`, `.endif`, and `.ifdef NAME`,
  `.ifndef NAME`, keep or leave out the lines between them.
- `.rept count, name` … `.endr` repeats its lines. `%name` counts from 0; the name can be
  left out.
- `.include "file.avm1"` reads another file, named relative to the listing's folder. The
  listing must be saved first, so that it has a folder.
- `.error "message"` stops with that message, for example in an `.if` that checks a
  macro's arguments.

Expressions have integers (`12`, `0x1f`), strings (`"a"`), names (a macro's arguments,
`.rept` counters and `.define`s), `defined(NAME)`, `true`, `false`, parentheses, and the
operators of C: `!`, `-`, `~`, `*`, `/`, `%`, `+` (it also joins strings), `-`, `<<`, `>>`,
`<`, `<=`, `>`, `>=`, `==`, `!=`, `&`, `^`, `|`, `&&` and `||`. Write the remainder
operator with a space after it (`a % b`), since `%b` is a reference. Inside strings and
comments, `%` is left as it is.

An error in a macro's lines names the line that used the macro, and the macro's own line:
`line 12: unknown action 'Pussh' (in macro say, line 3)`.

## WebAssembly to ActionScript

Code in C, C++, Rust or another language can be used from ActionScript 3.0: its compiler
makes a WebAssembly module, and `splashcraft-cli wasm` makes that a class in a SWC, whose
methods are the module's exported functions. Movies need SWF Player 10.2 or later; the
class runs in any player of ActionScript 3.0, without WebAssembly.

**In a document.** Choose **File > Import > Import WebAssembly…** and pick the `.wasm` file, or
drop it on the window, or use its menu in the Files panel. The dialog has:

- **Class**: the class's name, with its package if it is to be in one (`libs.Crc`).
- **SWC file**: the file to write, in the document's folder (the module's, for a document that
  isn't saved yet). A SWC that isn't from a WebAssembly module is never replaced.
- Code to start from, with the class's functions; **Copy** puts it on the clipboard, for the
  Actions panel.

**Import** writes the SWC and adds it to the library path (**File > ActionScript Settings…**).
When you build the module again, there is nothing to import: Test Movie and Publish see that the
`.wasm` file has changed and use it as it is now. The SWC itself stays as it was until you
import again, so do that before giving it to someone else or opening the document in another
program. Scripts do the same with `document.importWASM(uri, className)`.

**On the command line:**

```
rustc --crate-type cdylib --target wasm32-unknown-unknown -O -C panic=abort crc.rs
splashcraft-cli wasm crc.wasm --class libs.Crc -o crc.swc
```

The command lists the class's methods. In a frame script or a class:

```
var crc:Crc = new Crc();
var p:int = crc.buffer();               // where the library wants its data
var n:int = crc.writeString(p, "text");  // or crc.memory, a ByteArray
trace(crc.crc32(p, n));
```

- An `i32` is an `int`, an `f32` or `f64` a `Number`. An `i64` parameter is two `int`s,
  low half first; an `i64` result is the low half, and the high half is then in `$hi`.
- `memory` is the module's memory. Addresses are positions in it. `readString(address,
  length)` and `writeString(address, text)` read and write UTF-8 text; without a length,
  `readString` reads up to a zero.
- Functions that the module imports are given to the constructor, by module and name:
  `new Crc({env: {log: function(n:int):void { trace(n); }}})`.
- A WebAssembly trap (dividing by zero, an address outside the memory) is an `Error`. The
  16 bytes past the memory's end are the class's own: using those is no trap.
- Not read yet: threads, SIMD, exceptions, 64-bit memories, functions with several results,
  and modules that import their memory. For Rust, and for clang with `-mcpu=generic` or
  `-mcpu=mvp`, the usual settings are fine.
- `printf`, files and the rest of the standard library work: see below.
- The speed is that of ActionScript doing the same work. 64-bit integers are slow, as
  ActionScript has none; prefer 32-bit ones where time counts.

**Programs and the standard library.** Modules compiled for WASI (preview 1), the system
interface of C, C++ and Rust standard libraries, have a property `wasi`, the system they
run on. A program with a `main` function runs with `wasi.run`, which returns its exit code:

```
zig cc -target wasm32-wasi -O2 -Wl,--strip-all -o count.wasm count.c
splashcraft-cli wasm count.wasm --class Count
```

```
var c:Count = new Count();
c.wasi.writeFile("/data/in.txt", "some text");
c.wasi.onOutput = function(text:String, fd:int):void { log.appendText(text); };
var code:int = c.wasi.run("-v", "/data/in.txt");
trace(c.wasi.readText("/data/out.txt"));
```

- Files are in memory only, and last as long as the object. `writeFile(path, data)` takes a
  String or a ByteArray and makes the folders on the way; `readFile(path)` gives a ByteArray,
  `readText(path)` a String, both `null` for no such file; `list(path)` gives a folder's names.
- Output is traced line by line, or goes to the function `onOutput`: `fd` is 1 for the
  standard output, 2 for errors. `flush()` hands over a line that hasn't ended.
- `input(text)` adds to the standard input, which is otherwise at its end; `env` has the
  environment (`c.wasi.env.LANG = "C"`), `args` the arguments.
- A program runs once: make a new object to run it again. A library (`-mexec-model=reactor`)
  has a function `_initialize` instead, to be called once before the others. Code that calls
  `exit` outside `run` ends with a `splashcraft.wasm.WasiExit`, an Error with a `code`.
- Sleeping stops the movie until it is over. There are no network connections, no threads
  and no symbolic links. Random numbers are secure in SWF Player 11 and later.
- A function of the interface that the constructor is given
  (`{wasi_snapshot_preview1: {clock_time_get: …}}`) is used in place of the built-in one.

## SWF Contents

Window > SWF Contents lists the parts of a SWF movie and saves them as files. It needs no
open document. Click **Open SWF…**, or right-click a SWF in the Files panel and choose
**Show SWF Contents**. The panel lists the parts by kind, with each one's size, format or
length, and the name it is exported or linked under:

- **Frames**: the main timeline's frames, as PNG. The preview has a frame slider. Each
  frame is drawn by the player: the movie goes to that frame, stops there and runs its
  frame scripts, so what scripts draw is shown too.
- **Scripts**: the movie's ActionScript as assembly (`.avm1` or `.avm2`, see
  [Compile to Assembly](#compile-to-assembly)).
- **Bitmaps**: a JPEG, PNG or GIF is saved as stored. Lossless bitmaps and JPEGs with an
  alpha channel are saved as PNG.
- **Sounds** and **Stream sounds** (each timeline's): MP3 is saved as stored. ADPCM,
  Nellymoser, raw and G.711 sound is decoded to WAV.
- **Shapes**, **Morph shapes** (start and end), **Sprites** (frame 1), **Buttons** (Up,
  Over, Down and Hit) and **Static text** are saved as SVG, with gradients, bitmap fills,
  strokes, colour effects and masks. Static text also gets a `.txt` of its characters.
- **Fonts**: embedded outlines are saved as TrueType (`.ttf`), and DefineFont4 fonts as
  OpenType (`.otf`). Device fonts have no outlines, so they have nothing to save.
- **Text fields**: their text (`.txt`, or `.html` for HTML text).
- **Videos**: embedded video as FLV. Video that plays from outside the movie isn't in it.
- **Binary data**: as stored, with an extension guessed from its contents.

Select a part to preview it: a picture, a sound with **Play** and its waveform, or text.
Ctrl-click and Shift-click select several parts. Click a group's heading to fold it.
**Export Selected…** and **Export All…** ask for a folder and write the files there,
in a folder for each kind (`images`, `sounds`, `shapes`, `morphs`, `sprites`, `buttons`,
`fonts`, `texts`, `videos`, `binary`, `scripts`, `frames`), named by kind, number and
linkage name: `images/image_12_Logo.png`.

From the command line, `splashcraft-cli extract MOVIE.swf` writes the same files into
`MOVIE_extracted` (or `--out FOLDER`). `--frames all` (or `--frames 1,5-9`) adds frames,
at `--scale` times the stage size and with `--transparent` for no background.
`--only images,sounds` limits the kinds, and `--list` only lists the parts.

## Manuals

Help > Manuals (or Window > Other Panels > Manuals) opens the reference manuals: the
*ActionScript 2.0 Language Reference*, the *ActionScript 3.0 Language Reference*,
*ActionScript 2.0 Classes and Functions* and *ActionScript 3.0 Classes and Functions* (still being
written). They are part of SplashCraft and need no connection.

- The list on the left has the manuals, with the chapters of the one you are reading; the chapter
  shown has its sections below it. In a narrow panel the list is behind the **Contents ▼** button.
- **Back** and **Forward** go through the pages you have been to.
- Type in **Search** to list the sections with all the words you typed, in any case. Click one to
  go there; the x button ends the search.
- Text and examples can be selected and copied (Ctrl+C) into a script.

## Keyboard shortcuts, the Tools panel and font mapping

- **Edit > Keyboard Shortcuts…** lists the commands with their keys in seven groups: the
  Actions panel's (*Actions Panel Commands*), the debugger's window (*Debug Movie Commands*,
  kept for when SplashCraft has a debugger), the menus (*Drawing Menu Commands*), the
  Scripts panel's editor (*Script Edit Commands*, Ctrl+Enter there tests the movie), the
  Test Movie window's menus (*Test Movie Menu Commands*), the tools (*Tools Panel*) and
  *Workspace Accessibility Commands*. A key works where its group's commands do, so the
  same key can be one command in the Test Movie window and another in the main window.
  Workspace Accessibility: **Forward Panel Focus** (Cmd+F6) and **Backward Panel Focus** (Cmd+Shift+F6) move
  the focus through the panel groups (the Timeline first, then the docked panels right to
  left and top to bottom, then the floating ones); **Select Stage** (Cmd+Option+Home)
  deselects everything and focuses the stage; **Select Next / Previous Object** are Tab and
  Shift+Tab. The built-in set, *SplashCraft Standard*, can't be
  changed: *Duplicate Set…* first, then pick a command, click *Press key*, press the keys
  and click *Change* (+ adds another shortcut, − removes the selected one). A key another
  command had moves to this one. *Rename Set…*, *Delete Set* and *Export Set as HTML…* work
  on your own sets; OK puts the chosen set in use. The Text menu's keys are fixed.
- **Edit > Customize Tools Panel…** sets which tools each Tools panel button holds: click a
  button on the left, then *Add* a tool from the list or *Remove* one from *Current
  selection*. A button's first tool is the one it shows; a button with none is hidden.
  *Restore Default* puts back the standard panel.
- **Edit > Font Mapping…** lists the fonts the document's text and font symbols use that this
  computer doesn't have, and the font each is drawn and published with (*System Default Font*, which is
  `_sans`, unless you pick one). The same dialog comes up whenever you open a document
  that uses such fonts, even ones you mapped before. Pick a row, then a substitute font and
  style; **System Default** puts it back. OK keeps the mapping for every document; Cancel
  leaves it as it was (the document stays open).

## Document settings

Modify > Document… (Ctrl+J): the stage size, ruler units, background colour, frame rate and
Auto-Save. When you change the size, *Scale content with stage* scales everything on every
frame (by the smaller of the width's and the height's change; Preferences > General >
Scale Content says whether about the top left and whether locked and hidden layers are
scaled too), and *Adjust 3D Perspective
Angle* keeps the 3D view as it looked. *Match: Contents* sizes the stage to everything in
the movie and moves it to the top left; *Default* puts back the default size. *Make
Default* makes these settings the default for new documents of this type.

The **ruler units** are used by the rulers, the stage size, the Info panel, and X, Y, W and H in
Properties. Type just a number: it is taken in the document's units, whatever you write after
it. An inch is 72 pixels, a centimeter 28.5 and a point 1. With any unit but pixels the stage is
shown a third larger at 100%, as in legacy 5.5.

With nothing selected (and the Selection tool), the Properties panel shows the **Document**:

- **PUBLISH**: the Publish Settings profile and its **Publish Settings…** button, the
  **Player** and **Script** (the wrench opens the ActionScript settings, as **File >
  ActionScript Settings…** does), and the document **Class**. The pencil opens the class's
  file, or makes a new one from the class template (with no class typed, it asks for the
  name first). An ActionScript 3.0 class with no definition on the class path gets a warning;
  the class is kept either way.
- **PROPERTIES**: **FPS**, **Size** (in the ruler units; the wrench opens Modify > Document)
  and the **Stage** colour, edited in place. Each change is one undo step.
- **SWF HISTORY**: every Publish, Test Movie and Export Movie records the SWF's size and time
  in the document (the newest 20; the panel shows three). A warning sign marks a SWF more than
  50% larger than the one before, and **DEBUG** one published with Publish Settings' Permit
  debugging. **Log** (once there are more than three) lists them all in the Output panel;
  **Clear** empties the list.

A click on a frame in the Timeline shows the **Frame** instead. The click also selects what
the layer holds there, and the Frame stays shown until you change the selection on the stage.
The arrow button opens the Actions panel on the frame.

- **LABEL**: the frame label's **Name** and **Type** (Name, Comment or Anchor; greyed until
  the frame has a label). With several keyframes selected, they all get it.
- **TWEENING**, for a keyframe with a classic or shape tween:
  - **Ease** (the pencil edits a classic tween's custom ease: Cmd/Ctrl-click the curve to add
    a point, Backspace removes it, the arrow keys move it a pixel, ten with Shift; Cmd/Ctrl+C
    copies the curve shown and Cmd/Ctrl+V pastes it into another, until SplashCraft quits);
  - for a classic tween, **Rotate** with its number of turns, and **Snap**, **Orient to
    path**, **Sync** and **Scale**;
  - for a shape tween, **Blend**.

  A tween that can't play has a warning sign beside Ease; click it to see why. In the
  Timeline the same tween is drawn dashed. Both keyframes must have something on them, and
  there must be a keyframe after the span. A classic tween can't have an ungrouped shape
  (drawing objects and primitives are fine) or more than one symbol instance on a keyframe;
  groups, text and bitmaps aren't counted. A shape tween needs a shape (drawing objects and
  primitives included) on each keyframe and no symbol instances or groups; text and bitmaps
  beside the shape are fine, but show only on the keyframes, not during the tween. Several
  shapes on a keyframe pair up from left to right. Tweens are added and removed from the Insert menu and the
  Timeline's context menu.
- **SOUND**: the frame's sound, its **Effect** (the pencil edits the envelope) and **Sync**,
  greyed with "No sound selected" when there is none.

## Preferences

Edit > Preferences lists its categories on the left. **General**, **ActionScript**, **Auto
Format**, **Clipboard**, **Drawing**, **Text**, **Warnings** and **Publish Cache** are legacy
5.5's, with
its defaults:

- **On launch**: No Document, New Document, Last Documents Open (the documents open when
  you last quit), or the **Welcome Screen** (the default): while no document is open, the
  document area lists your recent documents, the new document types and the template
  categories, each a click away.
- **Undo**: **Document-level Undo** (the default) keeps one list of steps for the whole
  document. **Object-level Undo** keeps a list for each scene and each symbol: Edit > Undo,
  Redo and the History panel work on the list of the scene or symbol you are editing, so
  you can undo there without undoing what you did elsewhere since. With Object-level Undo,
  library changes (new, renamed, moved, deleted or updated items, item properties), adding,
  deleting and moving scenes, and Modify > Document can't be undone, and undoing a step
  that added to the library (such as Convert to Symbol) leaves the library as it is.
  Changing the mode while a document is open forgets every document's steps (an alert says
  so); the documents themselves don't change. **Levels** (2 to 300): how many steps each
  list keeps. **Open test movie
  in tabs** (Test Movie shows as a tab after the documents instead of a window of its own);
  **Auto-Collapse Icon Panels** (a panel opened from an icon column closes when you click
  elsewhere; off, it stays until you click its icon); **Show axes for 3d movie clips** (a
  selected 3D movie clip shows its red X, green Y and blue Z axes); **Named anchor on
  Scene** (a new document's first scene and each new scene start with a named anchor named
  after the scene); **Highlight color**: the layer's outline colour, or a colour for each
  kind of element (drawing objects, drawing primitives, groups, symbols, other elements);
  **Scale Content**: *Align top left* (off: the content stays centred on the stage) and
  *Include locked and hidden layers*, for Modify > Document's *Scale content with stage*;
  **Shift select** (off: a click adds to the selection);
  **Show tooltips**; **Contact-sensitive Selection and Lasso tools** (off: a marquee
  selects only what it encloses); **Span based selection** (a click on a frame selects its
  keyframe's whole span); **Auto-Recovery** (on, every 10 minutes): a copy of each changed
  document is written, `RECOVER_<name>.fla` beside a saved document and
  `RECOVER_<name>_<date and time>.fla` in the settings folder for an untitled one (all listed
  in `AutoRecoverFilenames.txt` there). Saving keeps the copy; closing the document deletes
  it. After a crash, open the `RECOVER_` file to get your work back: when SplashCraft ends
  because of an error of its own, it writes these copies first, even with Auto-Recovery off,
  and says where they are when you next start it. The first time, a
  saved document without Auto-Save asks whether to save it and turn Auto-Save on (Yes), or
  just keep the copy (No).
- **Pen tool:** Show pen preview (the segment to the pointer), Show solid points, Show
  precise cursors (a crosshair instead of the nib; Caps Lock switches between the two). **Connect lines**, **Smooth curves**, **Recognize lines** and **Click
  accuracy** tighten or loosen the snapping of line ends, the Pencil's smoothing and
  straightening in Straighten mode (Smooth mode follows its own Smoothing value only), and
  how near a click must be. **Recognize shapes**: in the Pencil's
  Straighten mode a closed stroke becomes an ellipse, a triangle or a rectangle when it is
  near one (Strict asks for a neater one, Tolerant takes a rougher one, Off never);
  otherwise Straighten keeps curves where the stroke curves and makes straight stretches
  lines. **IK Bone tool:** Auto Set Transformation
  Point.
- **ActionScript** (the Actions and Scripts panels; also the Actions panel menu's
  Preferences…): **Automatic indentation** (Return keeps the line's indentation, one tab
  more after a `{`; a `}` typed on an empty indented line moves back a tab), **Automatic
  close brace** (with indentation: Return after a `{` that ends its line adds the `}` on
  the line below), **Tab size**, **Code hints** and their **Cache size** (kept) and
  **Delay**, the **Font** (SplashCraft's own Hack, or any font on your computer; what it
  lacks is drawn in Hack) and its size, **Code coloring** and its colours (each one the
  theme's until you pick another; Reset to Defaults goes back to the theme's).
  **Open/Import** and **Save/Export** say how script files (`.as`, `.asc`, `.jsfl`) are read
  and written in the Scripts panel and by the Actions panel's Import Script and Export
  Script: *UTF-8 Encoding* reads UTF-8 (a file that isn't is read as Latin-1) and saves UTF-8
  with a byte-order mark; *Default Encoding* uses the system's code page (Mac Roman on a
  Mac, Windows-1252 on Windows, UTF-8 on Linux). A byte-order mark in a file always wins.
  Windows line endings (CRLF) are kept; the CR ones of old Mac files become LF. **Reload modified files**: when a script open in the Scripts panel
  was changed by another program, SplashCraft looks as it comes to the front: *Always*
  reloads it (your unsaved changes there are lost), *Never* leaves it, *Prompt* (the
  default) asks. **Class editor** is SplashCraft.
  **Language**: **ActionScript 2.0 Settings…** sets the global classpath (searched after a
  document's own; `.` is the document's folder, `$(UserConfig)` the settings folder).
  **ActionScript 3.0 Settings…** sets the Flex SDK path (where `[Embed]` finds Flex's
  `flex.swc`) and the global source path, library path and external library path, used by
  every ActionScript 3.0 document after its own. In the lists, **+** adds a path to type,
  **−** removes the selected one, the folder and SWC buttons browse for one (replacing the
  selected path), and the arrows move it.
- **Clipboard**: the bitmap Edit > Copy also offers other programs: **Type** (8-bit colour,
  24-bit colour, or 32-bit colour with transparency) and **Resolution** (72 dpi is one
  pixel a point; 144 dpi twice the size). It goes onto the system clipboard when you
  switch to another program, as long as nothing else was copied since. Pasting within
  SplashCraft still pastes the objects.

  What you copy in another program can be pasted on the stage with **Edit > Paste in Center**
  (Ctrl+V), as long as it was copied last. Text becomes static text, Times 12 black, in a field
  of fixed width; a picture becomes a bitmap in the library ("Bitmap 1"), with an instance in the
  middle of the view. Paste in Place doesn't take them. In the browser only text can be pasted.
- **Text**: **Font mapping default** (and its **Style**, for a font that has styles) is
  what a missing font nothing maps is drawn and published with: the "System Default Font"
  of Edit > Font Mapping (`_sans` at first). **Font mapping dialog: Show for missing fonts**
  brings Font Mapping up when you open a document that uses fonts this computer lacks.
  **Vertical text: Default text orientation** starts the Text tool vertical (left to
  right) in each new document, from the next time SplashCraft starts, as legacy 5.5 does.
  **Use ¥ key to insert \ character** makes a ¥ typed in the Actions and Scripts panels a
  backslash. **Font menus** (Properties' Family and Text > Font): **Show font names in
  English** (off: Japanese, Chinese and Korean fonts by their own names, the Japanese
  device fonts as `_ゴシック`, `_等幅`, `_明朝`; on: `_gothic`, `_gothicMono`, `_mincho`),
  and **Show font preview** with its size: each font's sample drawn in it ("Sample", or
  its own script's). Each font shows its kind, **Tt** (TrueType) or **O** (OpenType), and
  the fonts are in sections by script: Latin, Japanese, Traditional and Simplified Chinese,
  Korean, Arabic, Hebrew. The menus also list the document's missing fonts, as "(Font) System
  Default Font" or what it is mapped to. Show Asian and right-to-left text options are
  for TLF text, which SplashCraft doesn't have; Right to left text flow, No kerning and
  Text input window are kept but change nothing (legacy 5.5 showed no effect of them).
- **Publish Cache**: kept as legacy 5.5 has it (scripts read it too); SplashCraft keeps no
  publish cache.
- **Auto Format**: the Actions panel's Auto Format button. A script it can't lay out without changing the
  code is left as it is, and the status bar says so. Braces on their own line after
  `if`/`for`/`switch`/`do`/`try` and after `function` (legacy 5.5 counts `while` with
  `function`), `} else` together or not, a space after a function's name, spaces around
  operators, and multiline comments left as typed. The preview shows the effect. In an
  ActionScript 3.0 document legacy 5.5 formats less, and so does SplashCraft: only `var`
  and assignment statements are spaced (`x = f(a,b);`), and conditions, other statements
  and function expressions stay as typed.
- **Warnings**: the warnings with a *Don't show again.* box. Turning one off goes on as OK
  (or Yes) would. SplashCraft gives these, as legacy 5.5 does:
  - *inserting frames*: an embedded video dragged from the Library onto a keyframe shorter
    than the video. Yes inserts the frames it needs and pushes the later frames along; No
    places it as it is. (Import Video's *Expand timeline if needed* does the same without
    asking.)
  - *incompatibility warnings on feature controls*: when the document targets a player before
    8 (Publish Settings ▸ Player), Properties leaves out FILTERS and greys Blending, and
    before 10.2 it greys Visible. Choosing Cache as Bitmap, or Anti-alias for readability or
    Custom anti-alias for text, then shows an alert naming the player it needs, and nothing
    changes. **Publish Settings...** in the alert opens Publish Settings. With this warning
    off, Blending and Visible stay enabled. The alert still appears, and closing it turns
    the warning back on, as in legacy 5.5. Text set to readability or custom shows as
    *Anti-alias for animation* for those players.
  - *encoding conflicts*: the Actions panel's Export Script while ActionScript ▸ Save/Export
    is *Default Encoding*. Legacy 5.5 asks every time, whatever the text.
  - *symbol conversion*: making an instance that has its own script a Graphic (Properties).
    OK makes it a Graphic and its script is deleted.
  - *automatically generating classes*: a class with no definition on the class path.
  - *compiled clips defining classes*: Symbol Properties naming a class that a compiled clip
    in the library defines. Cancel goes back to the dialog.
  - *converting the selection, or several objects, to a symbol for a tween*.
  - *replacing the tween target*: a symbol dragged, or an object pasted, onto a motion tween
    span. OK makes it the tween's object.
  - *motion frame contains ActionScript*: Insert ▸ Motion Tween on a keyframe with a frame
    script. No tween is made.
  - *motion target contains ActionScript*: Insert ▸ Motion Tween on an object with its own
    script. The tween is still made.
  - *automatically converting from drawing object to group*: leaving a drawing object
    that holds something other than shapes (text, say). Cancel stays in it; OK leaves it as
    a group.
  - *automatically converting object to drawing object*: double-clicking a rectangle or oval
    primitive. OK makes it a drawing object and opens it for editing.
  - *IK bones not showing*: the Bone tool in an ActionScript 2.0 document. No bone is made.
  - *text needs embedded font*: Test Movie and Publish write a line in the Output panel when
    input text uses a font the document doesn't embed.
  - *RSL preloading causes all content to download before the first frame will play*:
    after Publish or Test Movie of a movie of more than one frame whose settings preload
    runtime shared libraries with the Preloader SWF (it names each library preloaded,
    "textLayout_2.0.0.232.swz for TLF Text"). OK only. A script's `publish()` or
    `testMovie()` writes the text in the Output panel instead. See
    [Runtime shared libraries](#runtime-shared-libraries).
  - *clearing SWF History* (Save as Template) and *auto-save and auto-recovery*.

  The others are greyed.

**SplashCraft** holds SplashCraft's own settings. All of them are kept in
`preferences.json` in the settings folder:

- **Appearance**: the UI theme. *Classic* is the legacy program's look (light grey panels,
  dark tab strips), *Light* has brighter panels and tab strips, and *Dark*, the default, has
  dark panels with light text and icons. The theme changes as you pick it; Cancel puts the
  old one back. The theme changes only SplashCraft's panels and editors, never the document:
  the stage, its contents and the movie look the same in every theme.
- **Scripts**: edit scripts in the Scripts panel, or in another program. A program is a
  command line: `%f` stands for the file, and without `%f` the file is added at the end
  (for example `code --goto %f`, or `gedit`). The snap and the Flatpak can't start the computer's
  programs by name: leave it empty there, and the system's own program for the file opens it. Quote paths that contain spaces. On macOS an
  application bundle such as `/Applications/BBEdit.app` also works.
- **Files panel**: the programs that open images, sounds and video. Leave one empty to use
  the system's program for that type.
- **Language server**: other editors can get SplashCraft's ActionScript checks through the
  Language Server Protocol. With it on, SplashCraft listens on `127.0.0.1` (this computer
  only) at the port set here, 6016 unless you change it. The dialog shows whether it is
  running and how many clients are connected. If another program already uses the port,
  the dialog says so; choose another port. Point your editor's generic LSP client at that TCP port. The server sends
  syntax errors as you type and lists functions and classes (document symbols). It needs
  SplashCraft to be running.
- **VS Code**: VS Code has no general LSP client, so it needs the *SplashCraft ActionScript*
  extension from SplashCraft's source (`editors/vscode`; `python3 build-vsix.py` makes the
  `.vsix`, then `code --install-extension` it). It opens `.as` and `.asc` files as
  ActionScript, colours them, and shows SplashCraft's errors and outline. To have
  SplashCraft open scripts in VS Code, choose *Edit scripts in another program* and enter
  `code`.

## Sizing a text field

Select a text field with the Selection tool to see its handles. Static text has four, at the
corners: dragging one sets the width, the text wraps to it and the height follows. Dynamic
and input text have eight and can be made taller too, but never lower than their text. The
opposite side stays where it is. The same handles show while you edit the text; the white one
tells you whether the width is fixed (a square) or follows the text (a circle).

Double-click the white handle, or any handle of a dynamic or input field, to make the width
follow the text again. Double-click a handle of selected static text to edit it with all of
it selected.

## Vertical text

Static text can run vertically: choose **Vertical** (columns from right to left) or
**Vertical, left to right** from the orientation button beside the text type in Properties, for the Text tool
before you click or for selected text. Each line is a column of upright characters going
down, one em per character (plus letter spacing); the line spacing separates the columns.
**Rotate** (shown for vertical text) turns the characters 90° clockwise, so each column reads
like a horizontal line turned on its side.

- A new right-to-left text starts its first column where you click, and later columns grow
  to the left.
- Drag a handle of the box up or down to fix the columns' length: the text then wraps
  there, and the alignment buttons place each column at the top, middle or bottom.
- While editing, Up and Down move along a column and Left and Right to the column beside.
- Dynamic and input text are always horizontal. Turning text back to horizontal keeps it
  where it was.
- Published movies show vertical text the way SWF files made by the original authoring tool do, so they
  play in any player.

## Commands, tools and SWF panels

The Commands menu has four commands of its own, then your saved ones:

- **Copy Font Name for ActionScript** copies the selected text's font name (the Text tool's when
  no text is selected), as `TextFormat.font` takes it. For a font
  that is missing on this computer it copies the name in the document, not the substitute's.
- **Copy Motion as XML** copies the motion of the selected frames, whose first must hold a symbol
  instance, as the XML the ActionScript 3.0 `fl.motion` classes read. A motion tween is written
  with a keyframe for each frame that changes; Adjust Color filters are left out, as the format
  has none.
- **Export Motion XML** saves the same XML to a file.
- **Import Motion XML** reads such a file onto the symbol instance in the selected frame: *Paste
  Motion Special* asks which properties to take, and the selected frames are replaced by the
  file's.

Exporting and importing files need the desktop app.

These are legacy extensions written in JSFL, which SplashCraft runs:

- **Commands**: `<settings folder>/Commands/*.jsfl`, listed in the Commands menu. *Save as
  Command* (History panel) writes here. Copy the legacy per-user `Configuration/Commands` to keep
  yours.
- **Tools**: `<settings folder>/Tools`: each tool's `.jsfl` with its options `.xml` and icon
  `.png`, as in the legacy `Configuration/Tools`. Loaded when SplashCraft starts.
- **SWF panels**: `<settings folder>/WindowSWF/*.swf` (and `names.xml`), listed in Window >
  Other Panels, as in the legacy `Configuration/WindowSWF`.

JSFL's `fl.configURI` is the settings folder.

While a command or script runs, the panels, the menus and the stage wait: only its own dialogs
take the mouse and the keys, and Quit (its shortcut or the window's close button) still works.

## JSFL: what SplashCraft adds and fixes

SplashCraft's JSFL is the legacy program's, with calls for what that one couldn't script,
and with its known JSFL bugs fixed (so a call does what its documentation says). The full
list, with what each replaced, is `jsfl-gaps.md` in the documentation in SplashCraft's source.

In a motion tween a script reads an object as it is at the playhead, and what it sets
(`scaleX`, `rotation`, `width`, `x`, `matrix`, `colorAlphaPercent`…) is keyed there.

A value SplashCraft can't keep (a frame rate over 120, a color like `"red"`, a layer type that
doesn't exist) and drawing on a locked or hidden layer are errors a script can catch with
`try`; nothing changes. A timeline has 65,535 frames at most.

Added calls:

- **Motion tweens** (`timeline.`): `splitMotion(frame)`, `joinMotion(start, end)`,
  `reverseKeyframes(frame)`, `reverseMotionPath(frame)`, `convertToFrameByFrame(frame)`
  (motion tweens and armatures), `insertPropertyKeyframe(group, frame)` and
  `clearPropertyKeyframe(group, frame)` (group: `"position"`, `"scale"`, `"skew"`,
  `"rotation"`, `"color"`, `"filter"` or `"all"`), `getViewKeyframes(frame)`,
  `setViewKeyframes(groups, frame)`, `copyMotionProperties(frame)`,
  `pasteMotionProperties(frame, groups)`; `pasteMotion({x, y, scaleX, scaleY, rotation,
  color, filters, blend, overrideScale, overrideRotation})` is Paste Motion Special;
  `synchronizeSymbols(start, end)`.
- **Shape hints** (`timeline.`, at a shape tween's first frame or end keyframe):
  `getShapeHints(frame)` (`{name, start: {x, y}, end: {x, y}}`), `addShapeHint(frame)` (its
  letter), `setShapeHint(name, start, end, frame)`, `removeShapeHint(name, frame)`,
  `removeAllShapeHints(frame)`.
- **3D**: a movie clip instance's `rotationX`, `rotationY`, `rotationZ`, `z`,
  `centerPoint3DX`, `centerPoint3DY`, `centerPoint3DZ`; `document.viewAngle3D` and
  `document.vanishingPoint3D` (`{x, y}`).
- **IK**: `document.addBone(head, tail [, from, to])` between two instances,
  `document.addShapeBone(shape, from, to [, joint])`; `timeline.getArmature(frame)` (type,
  style, springs, ease, poses, bones by node name), `setArmatureProperties({type, style,
  springs, ease, easeType}, frame)`, `setBoneProperties(node, {name, speed, pinned, rotation,
  x, y, springStrength, springDamping}, frame)`, `insertPose`, `clearPose`, `copyPose`,
  `cutPose`, `pastePose`, `poseBone(node, point, frame)`, `removeArmature`,
  `getShapeBindings(frame)`, `bindShape("add" | "toggle" | "only", points, node, frame)`. A
  layer holding an armature reads `layerType` `"armature"`.
- **Behaviors** (ActionScript 2.0): `fl.getBehaviorDefinitions()`; on the selected button or
  movie clip, else the current frame: `document.getBehaviors()`, `addBehavior(name, values,
  event)`, `removeBehavior(i)`, `setBehaviorEvent(i, event)` (an event such as `"press"`, or
  `{key: "a"}` / `{key: "Left"}` for On Key Press), `moveBehavior(i, down)`,
  `editBehavior(i, values)`.
- **Strings**: `document.getStringsSettings()`, `setStringsSettings({languages,
  defaultLanguage, replace, url})`, `getStrings()`, `setString(id, lang, text)`,
  `removeString(id)`, `setStageLanguage(lang)`; a text field's `localizationStringID`. The
  table's XLIFF files are written when the script saves the document.
- **Deco and Spray Brush**: `document.decoPaint(points, settings)`, `sprayPaint(points,
  settings)`, `getDecoSettings()`, `setDecoSettings(settings)`; `settings.effect` is one of
  `vineFill`, `gridFill`, `symmetryBrush`, `brush3d`, `buildingBrush`, `decoratedBrush`,
  `fireAnimation`, `flameBrush`, `flowerBrush`, `lightningBrush`, `particleSystem`,
  `smokeAnimation`, `treeBrush` (see `getDecoSettings()` for the rest).
- **Tools**: `fl.selectTool(name)` for every tool (`arrow`, `bezierSelect`, `freeXform`,
  `fillXform`, `lasso`, `pen`, `text`, `line`, `rect`, `rectPrimitive`, `oval`,
  `ovalPrimitive`, `polystar`, `pencil`, `brush`, `sprayBrush`, `deco`, `inkBottle`,
  `bucket`, `eyeDropper`, `eraser`, `hand`, `magnifier`, `rotate3D`, `translate3D`, `bone`,
  `bind`, …), `fl.tools.activeToolName`, and the options `fl.tools.brushSize`, `brushShape`,
  `eraserSize`, `eraserShape`, `eraserMode`, `lockFill`, `gapSize`, `lassoPolygonMode`;
  `primitiveOptions` (the Rectangle and Oval Primitive tools': `cornerRadius`, `lockCorners`,
  `startAngle`, `endAngle`, `innerRadius`, `closePath`), `shapeOptions` (the Rectangle and Oval
  tools' own, the same names) and `polystarOptions` (`style`, `sides`, `starPointSize`).
  `document.addNewPrimitiveOval` draws with the Oval Primitive tool's angles and inner
  radius, and `addNewPrimitiveRectangle`'s roundness is the corner radius.
  When a script ends, the Tools panel shows the tool, options, fill and stroke it left.
- **Other**: `document.findAndReplace({for, find, wholeWord, matchCase, regex, replace, …})`;
  `document.getViewSettings()` / `setViewSettings()` (grid, guides, snapping);
  `document.rulerUnits`, `autoSave`, `autoSaveMinutes`; `library.copyItems(names)`,
  `cutItems`, `pasteItems()` between documents; `fl.saveAsTemplate(doc, name, category,
  description)`; a fill's `focalPoint`; `document.advancedSmoothSelection(below, above,
  strength)` and `advancedStraightenSelection(strength)` (Modify ▸ Shape ▸ Advanced Smooth… and
  Advanced Straighten…; `null` for an angle box left unticked).
- **SWF code and parts** (the Scripts panel's assembly and the
  [SWF Contents](#swf-contents) panel; files by `file:///` URI):
  - `fl.disassembleSWF(uri [, {pool, stripDebug}])` returns a SWF's, SWC's or ABC file's
    scripts as `.avm1` or `.avm2` assembly, with source lines from an `.swd` beside it.
  - `fl.assemble(text [, {kind, baseURI, saveURI, includeURI}])` assembles a listing,
    macros included. The code goes into `baseURI` (a SWF), else the movie its `.movie`
    line names (a SWF, or the current document published), else a new movie. It writes
    `saveURI` and returns `true`, or without one returns the SWF's bytes as an array.
    `.include` reads beside `includeURI` (a file, or a folder ending in `/`), else beside
    `saveURI`. `kind` (`"avm1"` or `"avm2"`) is found from the text when left out.
    Errors can be caught, and name the line: `line 2: unknown action 'Frobnicate'`.
  - `fl.decompileSWF(uri)` returns ActionScript from a SWF's bytecode (or a SWC's or an ABC
    file's) or from an `.avm1` or `.avm2` listing. ActionScript 1.0/2.0 code comes back as
    ActionScript 1.0, and ActionScript 3.0 code as ActionScript 3.0, each script's file
    under a `// ---- PATH` line.
  - `fl.convertWASM(uri [, className, swcURI])` makes a SWC of a WebAssembly module and returns
    `{className, swcURI, functions, imports, wasi, example}`;
    `document.importWASM(uri [, className, swcURI])` also adds it to the document's library
    path. See [WebAssembly to ActionScript](#webassembly-to-actionscript).
  - `fl.getSWFContents(uri)` returns `{version, width, height, frameRate, frameCount,
    actionScript, backgroundColor, scripts, items}`; each item is `{kind, folder, id, name,
    title, info}` (`kind` is `image`, `sound`, `stream`, `shape`, `morph`, `sprite`,
    `button`, `font`, `text`, `field`, `video` or `data`).
  - `fl.exportSWFContents(uri, folderURI [, {only, frames, scale, transparent, scripts}])`
    writes the files Export does and returns `{written, leftOut}`. `only` lists kinds or
    folders (`["images", "sounds", "scripts", "frames"]`). `frames` is `"all"`, `"1,5-9"`
    or an array of numbers; frames are left out without it. `scripts: false` leaves the
    scripts out.
- **Members the legacy program lacked though its documentation lists them**:
  `fl.selectElement(element, editMode)`, `timeline.copyMotionAsAS3()` (onto the clipboard),
  `document.setStageVanishingPoint` and `loadCuepointXML`, a frame's `tweenInstanceName`
  that names a motion tween's instance, a movie clip's `usesBackgroundColor` (also by the
  legacy name `useBackgroundColor`), and `fl.removeEventListener(type)` without a listener
  id (all of that type's listeners the script added).

The `fl` preferences a script reads and sets (`packagePaths`, `sourcePath` and
`as3PackagePaths`, `libraryPath`, `externalLibraryPath`, `flexSDKPath`,
`contactSensitiveSelection`, the `publishCache…` values) are saved in `preferences.json`;
`packagePaths` is the ActionScript 2.0 class path publishing searches (`$(UserConfig)` is
the settings folder). Event listeners (`fl.addEventListener`) go on after their script
has ended, until a script removes them with `fl.removeEventListener(type, id)` or SplashCraft
closes: `documentNew`, `documentOpened`, `documentClosed`, `documentChanged` (another
document is in front), `layerChanged` and `frameChanged` (also while playing), and
`mouseMove` (the pointer over the stage, at `fl.tools.penLoc`). An error in a listener isn't
reported, what a listener does calls no listeners, and in the browser version, and for a
tool's or panel's script, listeners last only while that script runs. `fl.clipCopyString`, `fl.openScript`,
`fl.closeAllPlayerDocuments`, `timeline.startPlayback` / `stopPlayback` and `fl.quit` take effect
when the script ends; `fl.quit(false)` gives up changed documents without asking.
`document.exportSWF()` and `exportPNG()` without a file ask for one (false when cancelled), and
`document.testScene()` tests the current scene alone. `fl.actionsPanel.getScriptAssistMode` and `setScriptAssistMode` read and
switch the Actions panel's Script Assist. An extensible tool's `setPI("shape")` shows FILL AND
STROKE in the Properties panel while the tool is active. `showPIControl("fill", false)` or
`enablePIControl("stroke", false)` greys that control.

Fixed: for example `actionScript` gives a script with its own line breaks, `colorMode` stays
`"alpha"` for an alpha-only instance, `fontItem.bold = false` takes, `useDeviceFonts` works,
a primitive's `width` and `height` size it as the Properties panel does,
`setPlayerVersion("FlashPlayer9")` works, `exportPNG` uses the document's PNG settings,
`setBits` reads 24-bit data, `renameItem(name, path)` in the Motion Presets panel renames
that item, and calls the legacy program aborted on throw an ordinary error a script can catch.
Calls it aborted on, or answered against its documentation, now do what the documentation
says: `unlockAllElements` with nothing locked, `library.expandFolder` with a name that isn't
there (false), `timeline.setGuidelines` (true or false, not 0), a scene timeline's
`libraryItem` (null), `getElementProperty` of differing values (null). `rotate3DSelection`
writes degrees (the legacy program's JSFL wrote radians, its tools degrees), a byte array
stored as persistent data reads back as the bytes, `fill.matrix` reaches the selected
shapes, and an input text field's accessibility name, description, shortcut and tab index
are kept and saved. A component List parameter's `removeItem` removes the choice, and its
choices can be read (both stopped the legacy program's script). `library.setItemProperty` with
several items selected sets those that have the property.

## Other settings

- **Filters**: filter presets are `<settings folder>/Filters/<name>.xml`, the format of
  the legacy `Configuration/Filters`. *Save as* and *Rename* write here.
- **Font embedding**: the character ranges of the Font Embedding dialog are built in. With
  `<settings folder>/FontEmbedding/UnicodeTable.xml` from the legacy configuration, the legacy
  ones are used instead: the East Asian ranges differ a little in symbols and rare characters.
- **Spelling**: Hunspell dictionaries (`.aff` and `.dic`) in `<settings folder>/Dictionaries`
  are found before the system's.
- **Swatches**: *Save as Default* in the Swatches panel writes `Swatches/Default.clr`;
  without it the default is the legacy web-safe palette.
- **Workspaces**: saved workspaces are `Workspaces/<name>.json`. The legacy workspace files
  aren't read; its layouts are built in.

Fonts are the system's (and `SPLASHCRAFT_FONT_DIRS`), not the settings folder's.

## What is built in

Without anything in the settings folder, SplashCraft has:

- AS3 compiling for every legacy 5.5 target (its own `playerglobal.swc`, `airglobal.swc`,
  `textLayout.swc` and `flex.swc`), AS2 compiling (its own intrinsic classes);
- its own runtime IK library (`ik.swc`, the `fl.ik` classes), so armatures set to Runtime
  can be dragged with the mouse in published movies (armatures of instances and of shapes,
  on the main timeline or inside movie clips and graphics; not in buttons);
- HTML templates that play movies with Ruffle;
- an Actions panel toolbox, code hints and colouring;
- the font embedding character ranges;
- starter templates and 20 motion presets;
- the legacy web-safe swatches and built-in workspaces.

Empty without the legacy files: the Components panel, Common Libraries, Code Snippets, the
Commands menu's extensions, extensible tools and SWF panels, and the AS2 `mx` classes.

## Files SplashCraft writes

Besides the folders above that it adds to (Custom Presets, Templates, Commands, Filters,
Swatches, Workspaces), SplashCraft writes these files in the settings folder:

| File | Holds |
|---|---|
| `recent.json` | Recently opened files |
| `workspace.json` | The last panel layout |
| `new-document.json` | New document defaults (*Make Default*) |
| `spelling.json`, `Personal Dictionary.txt` | Spelling setup and your words |
| `save-template-warning-off` | *Don't show again* for Save as Template |
| `Project/Project Preferences.xml` | The Project panel's projects and options |
| `preferences.json` | Edit > Preferences: theme, script editor, programs, language server, the legacy categories |
| `files-panel.json` | The Files panel's folder, filter and type |
| `scripts.json` | The Scripts panel's recent files, open tabs and method order |
| `Keyboard Shortcuts/*.json`, `keyboard-shortcuts.json` | Your shortcut sets, and the one in use |
| `tools-panel.json` | Customize Tools Panel's layout |
| `font-mapping.json` | Font Mapping's substitutes |
| `test-movie.json` | The Test Movie window's Bandwidth Profiler, graph and download settings |

## Automating SplashCraft with MCP

SplashCraft includes a server for the [Model Context
Protocol](https://modelcontextprotocol.io) (MCP), so an AI assistant or any MCP client can
open, inspect, edit, render and save documents. It runs without a window:

```
splashcraft mcp                   (start with no document)
splashcraft mcp --file movie.fla  (start with movie.fla open)
```

It speaks JSON-RPC 2.0 over standard input and output, one message per line, so the client
starts it as a local ("stdio") server.

### Connecting a client

**Claude Code**:

```
claude mcp add splashcraft -- /path/to/splashcraft mcp
```

With the AppImage, give its full path in place of `/path/to/splashcraft`.

With the snap installed, the server is its own command, `splashcraft.mcp`:

```
claude mcp add splashcraft -- splashcraft.mcp
```

With the Flatpak, run it through `flatpak`:

```
claude mcp add splashcraft -- flatpak run com.blueocty.SplashCraft mcp
```

**Claude Desktop and other clients** that use an `mcpServers` configuration file:

```
{
  "mcpServers": {
    "splashcraft": {
      "command": "/path/to/splashcraft",
      "args": ["mcp", "--file", "/path/to/movie.fla"]
    }
  }
}
```

Use the full path of the `splashcraft` program (for the snap, `/snap/bin/splashcraft.mcp`
with `"args": ["--file", …]`; for the Flatpak, `flatpak` with `"args": ["run",
"com.blueocty.SplashCraft", "mcp", …]`); leave out `--file` to start empty.

### What it can do

The server holds one document at a time, separate from any SplashCraft window. Its tools
include:

- **Documents**: `open`, `new_document`, `save` (to its file or a new path),
  `document_info`, `set_document` (stage size, frame rate, background).
- **Looking**: `get_timeline` and `get_element` (as JSFL's object model reports them),
  `list_library`, and `render_frame`, which returns a frame as a PNG image so the assistant
  can see the result.
- **Drawing**: `draw_shape` (rectangles, ovals, lines, polystars), `add_primitive`, `pen`,
  `freehand` (pencil, brush, eraser), `paint_bucket`, `text`, `import_bitmap`.
- **Editing**: moving and transforming elements and shape parts, `group`, `arrange`,
  `align`, `combine_objects`, `modify_shape`, `distort`, `gradient_transform` (a
  gradient or bitmap fill's placement, skew and focal point), `find_replace` (Edit > Find
  and Replace: find, or replace all), `convert_to_symbol`,
  `swap_symbol`, `library` operations.
- **Timeline**: `timeline_frames` (frames, keyframes, tweens, frame scripts, labels) and
  `timeline_layer`.
- **History**: every edit is one step; `undo` and `redo`.
- **Anything else**: `run_jsfl` runs a JSFL script with the document as
  `fl.getDocumentDOM()` and returns its `fl.trace` output. For example, to write a SWF:

```
fl.getDocumentDOM().exportSWF("file:///home/me/movie.swf");
```

Elements are addressed as in JSFL: a timeline (a `scene` index or a `symbol` name), then
`layer`, `keyframe` and `element` indices, counting from 0. Positions are in pixels.

A call with an argument the tool doesn't have, a value out of range (the same limits as in
SplashCraft's panels and dialogs), or a layer, frame, element or library item that isn't there
changes nothing: its answer is an error that names the argument.

### Tips

- Edits stay in the server until it `save`s. A document open in a SplashCraft window doesn't
  see them: save from the server, then reopen the file in the window (and don't edit it in
  both at once).
- The server publishes with SplashCraft's built-in SWCs and HTML templates; it doesn't read
  the settings folder.
- Ask the assistant to `render_frame` after a change to check it, and to `save` to a new file
  name until you're happy with the result.

## Environment variables

| Variable | Effect |
|---|---|
| `XDG_CONFIG_HOME` | Linux: where the settings folder is |
| `SPLASHCRAFT_MOTION_PRESETS` | Another Motion Presets folder |
| `SPLASHCRAFT_CODE_SNIPPETS` | Another Code Snippets file |
| `SPLASHCRAFT_UNICODE_TABLE` | Another font embedding character table |
| `SPLASHCRAFT_FONT_DIRS` | More font folders |
| `SPLASHCRAFT_WINDOW_POS` | `x,y`: where the window opens on the desktop (X11) |
| `SPLASHCRAFT_AS3_CONFIG` | Command line (`splashcraft-cli publish`): the legacy `ActionScript 3.0` folder |
