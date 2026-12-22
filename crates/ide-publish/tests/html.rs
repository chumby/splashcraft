//! HTML pages against legacy 5.5's: two documents published with 21 sets of HTML settings and every
//! template, and a third with static text, a button's `getURL` and an anchor published with 10
//! more. Each variant's publish profile is legacy 5.5's own export.
//!
//! The templates and legacy 5.5's pages are legacy 5.5's own text, so they aren't in the
//! repository; without them the test says so and passes.

/// Without legacy 5.5's templates in the settings folder the page is SplashCraft's Ruffle one, with
/// the HTML settings in Ruffle's spellings; each built-in template can be asked for.
#[test]
fn ruffle_templates_without_settings_folder() {
    let doc = ide_model::Document::new_blank("movie");
    let mut h = ide_publish::html::HtmlSettings::of(&doc);
    h.paused = true;
    h.quality = 1;
    h.scale = 3;
    h.h_align = 0;
    h.v_align = 2;
    h.window_mode = 2;
    let facts = ide_publish::html::MovieFacts::default();
    let none = |_: &str| None;
    let input = ide_publish::html::PageInput {
        swf: "movie.swf",
        image: None,
        version: 10,
        facts: &facts,
        read: &none,
    };
    let page = |h: &ide_publish::html::HtmlSettings| {
        String::from_utf8(ide_publish::html::page(&doc, h, &input).unwrap().html).unwrap()
    };
    let html = page(&h);
    for want in [
        "<title>movie</title>",
        "#movie { width: 550px; height: 400px; }",
        "url: \"movie.swf\"",
        "backgroundColor: \"#ffffff\"",
        "quality: \"low\"",
        "scale: \"noscale\"",
        "salign: \"LB\"",
        "wmode: \"transparent\"",
        "menu: true",
        "autoplay: \"off\"",
        "unmuteOverlay: \"hidden\"",
        "https://unpkg.com/@ruffle-rs/ruffle",
    ] {
        assert!(html.contains(want), "{want} not in\n{html}");
    }
    assert!(!html.contains("$DF") && !html.contains("$R"), "{html}");
    for (name, _) in ide_publish::html::BUILT_IN {
        h.template = name.to_owned();
        let html = page(&h);
        assert!(
            html.contains("movie.swf") && !html.contains("$TT"),
            "{name}"
        );
    }
    h.template = "Ruffle Object Markup.html".into();
    let html = page(&h);
    // Documents saved with the template's earlier name get the same page.
    let mut old = h.clone();
    old.template = "Ruffle Flash Markup.html".into();
    assert_eq!(page(&old), html);
    assert!(
        html.contains("<param name=\"movie\" value=\"movie.swf\" />"),
        "{html}"
    );
    assert!(
        html.contains("<param name=\"play\" value=\"false\" />"),
        "{html}"
    );
    h.template = "Ruffle Self-hosted.html".into();
    assert!(page(&h).contains("<script src=\"ruffle/ruffle.js\"></script>"));
}
