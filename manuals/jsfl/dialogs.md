# Talking to the User

## Short questions

| Call | Does |
|---|---|
| `alert(text)` | Shows a text |
| `confirm(text)` | Asks; `true` for OK, `false` for Cancel |
| `prompt(text [, answer])` | Asks for a line of text; `null` for Cancel. `answer` is there to begin with |

```jsfl?part
var name = prompt("New name for the selected layer", "Background");
if (name) {
    fl.getDocumentDOM().getTimeline().setLayerProperty("name", name);
}
```

These are functions of their own, not members of `fl`.

## The Output panel

| Call | Does |
|---|---|
| `fl.trace(text)`, `fl.outputPanel.trace(text)` | Writes a line |
| `fl.outputPanel.clear()` | Empties the panel |
| `fl.outputPanel.save(uri [, append])` | Writes what is in it to a file, after what is there with `true` |

This is the way to a report that can be kept:

```jsfl
fl.outputPanel.clear();
var layers = fl.getDocumentDOM().getTimeline().layers;
for (var i = 0; i < layers.length; i++) {
    fl.trace(layers[i].name + ": " + layers[i].frameCount);
}
fl.outputPanel.save("file:///work/report.txt");
```

```text?output
Layer 1: 1
```

## Errors of the compiler

`fl.compilerErrors.save(uri [, append])` writes what is in the Compiler Errors panel to a file, and
`fl.compilerErrors.clear()` empties it. Together with `publish()` a script can check many movies.

## Windows of your own

For more than one question, describe a window in an XML file and show it with
`document.xmlPanel(uri)`:

```xml
<dialog id="rename" title="Rename" buttons="accept, cancel">
  <grid>
    <columns><column/><column/></columns>
    <rows>
      <row>
        <label value="Begins with:" control="start"/>
        <textbox id="start" value="btn_"/>
      </row>
      <row>
        <label value="In:"/>
        <menulist id="where">
          <menupop>
            <menuitem label="Selected items" value="selected" selected="true"/>
            <menuitem label="All items" value="all"/>
          </menupop>
        </menulist>
      </row>
    </rows>
  </grid>
</dialog>
```

```jsfl?part
var folder = fl.scriptURI.substring(0, fl.scriptURI.lastIndexOf("/") + 1);
var answer = fl.getDocumentDOM().xmlPanel(folder + "rename.xml");
if (answer.dismiss == "accept") {
    fl.trace(answer.start + " " + answer.where);
}
```

`xmlPanel()` waits until the window closes and gives an object: `dismiss` is `"accept"` or
`"cancel"`, and each control's value is there by its `id`, always as text.

SplashCraft has two calls more, which need no document: `fl.xmlPanel(uri)`, and
`fl.xmlPanelFromString(xml)` with the text itself.

The elements:

| Element | Is |
|---|---|
| `dialog` | The window: `title`, and `buttons` from `accept`, `cancel`, `help` |
| `vbox`, `hbox`, `grid` with `columns` and `rows` | How things are arranged: below, beside, in a table |
| `label`, `description` | A text: `value`, and `control` for the one it belongs to |
| `textbox` | A line to type in; `multiline="true"` for more |
| `checkbox`, `radiogroup` with `radio` | Things to tick; one of several |
| `menulist`, `listbox` | A menu; a list. The entries are `menuitem` and `listitem` |
| `button` | A button; `oncommand` has the script for it |
| `colorchip` | A color |
| `popupslider` | A number, with `minvalue` and `maxvalue` |
| `choosefile` | A file |
| `separator`, `spacer` | A line; room |
| `targetlist` | A clip on the stage |
| `flash` | A movie, with `src`, `width`, `height`. SplashCraft doesn't show it |
| `property` | A value without a control |

### While it is open

The script of an `oncommand` attribute works on the window with `fl.xmlui`:

| Call | Does |
|---|---|
| `fl.xmlui.get(id)`, `fl.xmlui.set(id, value)` | Reads and sets a value |
| `fl.xmlui.getEnabled(id)`, `fl.xmlui.setEnabled(id, on)` | Whether a control can be used |
| `fl.xmlui.getVisible(id)`, `fl.xmlui.setVisible(id, on)` | Whether it is seen |
| `fl.xmlui.getControlItemElement(id)`, `fl.xmlui.setControlItemElement(id, item)` | The entry chosen in a list, as `{label, value}` |
| `fl.xmlui.setControlItemElements(id, items)` | All entries, an array of these |
| `fl.xmlui.accept()`, `fl.xmlui.cancel()` | Closes the window |

A movie inside the window reaches the same values with `XMLUI` of
[ActionScript 3.0](../as3-classes/authoring.md#xmlui).
