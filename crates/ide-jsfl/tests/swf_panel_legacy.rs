//! `fl.swfPanels`, `fl.getSwfPanel` and `swfPanel.call` / `setFocus` against legacy 5.5's run of
//! the same script, with a settings folder laid out as the Mac's: `WindowSWF` holding Project.swf,
//! Code Snippets.swf and names.xml. Hosts here run no panels, as legacy 5.5's had no callbacks to
//! answer the probe's calls.

/// MMExecute's value: the script's last expression as `String(value)` gives it.
#[test]
fn script_result_is_its_value_as_a_string() {
    for (script, want) in [
        ("1 + 2", "3"),
        ("fl.getDocumentDOM()", "null"),
        ("undefined", "undefined"),
        ("'a' + 'b'", "ab"),
    ] {
        let out = ide_jsfl::run(script, ide_jsfl::default_host());
        assert_eq!(out.result.as_deref(), Some(want), "{script}");
    }
}
