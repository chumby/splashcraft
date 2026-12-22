# stdmx — names of legacy 5.5's `mx` classes

Generated from the `__Packages.mx.*` registration blocks in legacy-published SWFs of the corpus.
Each file records only facts visible in that compiled output: the class name, its superclass, its
method names, and which members are getters and setters. There are no types and no code.

This lets scripts that use v2 components (`var g:RadioButtonGroup; g.enabled = true;`) call setters
and getters directly, as legacy 5.5 does. The folder is built into the library and searched after
every class path, so real `mx` sources on the class path (legacy 5.5's own `Classes` folder, or a
project's copy) are compiled instead. It is never on the IDE's class path (`as2c_home`).

Legacy 5.5 uses only the getters a component type declares itself, not inherited ones:
`TextInput.text` is a getter call, while `TextInput.enabled` and `CheckBox.selected` stay plain.
That is fitted to the corpus (`Options::count_rules.own_props_intrinsic`); the reason is not known.
