# fl.lang — SplashCraft's runtime Strings library (ActionScript 3.0)

Written for SplashCraft (not a copy): `fl.lang.Locale`, the class a published movie uses when
its Strings panel replaces strings at runtime, with the documented public API. A movie whose
strings are replaced automatically calls, from its main timeline class's constructor (as
legacy 5.5 generates it):

    Locale.setDefaultLang("en");
    Locale.addXMLPath("de", "de/movie_de.xml");
    Locale.addXMLPath("en", "en/movie_en.xml");
    Locale.initialize();
    Locale.loadLanguageXML("");

and for each text field with a string ID, from a `__setStr_…` method: the string straight
away once the language is loaded, or `addDelayedInstance(field, id)` (or, before the field
exists, `addDelayedInstance({parent: this, instanceName: name}, id)`) to fill it when it is.

"Via ActionScript at runtime" sets `Locale.autoReplace = false` instead of initializing, and
the movie's own code calls `loadLanguageXML` and `loadString`.

The language files are the Strings panel's XLIFF (`<trans-unit resname="ID"><source>…`).
`loadLanguageXML("")` takes the player's language (`Capabilities.language`) if a file was
added for it, else the default language. Each language's paths are tried in order until
one loads.
