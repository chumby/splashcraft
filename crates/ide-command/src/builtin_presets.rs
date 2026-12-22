//! SplashCraft's own default Motion Presets, used when the settings folder has none of legacy 5.5's
//! (the Motion Presets panel and JSFL `fl.presetPanel`): fades, slides, zooms, blurs, spins and a
//! few lively ones. Each is a small table of keyframes, written as the `<AnimationCore>` XML legacy
//! 5.5's presets and motion tweens use (positions relative to where the instance is, scales in
//! percent, alpha in percent, blur in pixels; 24 frames a second).

/// A property's keyframes: (frame, value).
type Keys = &'static [(u32, f64)];

struct Spec {
    name: &'static str,
    frames: u32,
    /// The TimeMap strength of the eased properties: positive eases out, negative eases in.
    ease: i32,
    x: Keys,
    y: Keys,
    rotation: Keys,
    scale: Keys,
    alpha: Keys,
    blur: Keys,
}

const NONE: Keys = &[];

const fn spec(name: &'static str, frames: u32, ease: i32) -> Spec {
    Spec {
        name,
        frames,
        ease,
        x: NONE,
        y: NONE,
        rotation: NONE,
        scale: NONE,
        alpha: NONE,
        blur: NONE,
    }
}

const FADE_IN: Keys = &[(0, 0.0), (11, 100.0)];
const FADE_OUT: Keys = &[(0, 100.0), (11, 0.0)];
const IN: Keys = &[(0, 0.0), (14, 100.0)];
const OUT: Keys = &[(0, 100.0), (14, 0.0)];

const SPECS: &[Spec] = &[
    Spec {
        alpha: FADE_IN,
        ..spec("fade-in", 12, 0)
    },
    Spec {
        alpha: FADE_OUT,
        ..spec("fade-out", 12, 0)
    },
    Spec {
        x: &[(0, 0.0), (14, 250.0)],
        alpha: IN,
        ..spec("slide-in-left", 15, 60)
    },
    Spec {
        x: &[(0, 0.0), (14, -250.0)],
        alpha: IN,
        ..spec("slide-in-right", 15, 60)
    },
    Spec {
        y: &[(0, 0.0), (14, 200.0)],
        alpha: IN,
        ..spec("slide-in-top", 15, 60)
    },
    Spec {
        y: &[(0, 0.0), (14, -200.0)],
        alpha: IN,
        ..spec("slide-in-bottom", 15, 60)
    },
    Spec {
        x: &[(0, 0.0), (14, -250.0)],
        alpha: OUT,
        ..spec("slide-out-left", 15, -60)
    },
    Spec {
        x: &[(0, 0.0), (14, 250.0)],
        alpha: OUT,
        ..spec("slide-out-right", 15, -60)
    },
    Spec {
        y: &[(0, 0.0), (14, -200.0)],
        alpha: OUT,
        ..spec("slide-out-top", 15, -60)
    },
    Spec {
        y: &[(0, 0.0), (14, 200.0)],
        alpha: OUT,
        ..spec("slide-out-bottom", 15, -60)
    },
    Spec {
        scale: &[(0, 10.0), (11, 100.0)],
        alpha: FADE_IN,
        ..spec("zoom-in", 12, 50)
    },
    Spec {
        scale: &[(0, 100.0), (11, 10.0)],
        alpha: FADE_OUT,
        ..spec("zoom-out", 12, -50)
    },
    Spec {
        blur: &[(0, 30.0), (11, 0.0)],
        alpha: FADE_IN,
        ..spec("blur-in", 12, 40)
    },
    Spec {
        blur: &[(0, 0.0), (11, 30.0)],
        alpha: FADE_OUT,
        ..spec("blur-out", 12, -40)
    },
    Spec {
        rotation: &[(0, 0.0), (23, 360.0)],
        ..spec("spin", 24, 0)
    },
    Spec {
        rotation: &[(0, 0.0), (23, -360.0)],
        ..spec("spin-reverse", 24, 0)
    },
    Spec {
        scale: &[
            (0, 100.0),
            (6, 115.0),
            (12, 100.0),
            (18, 115.0),
            (23, 100.0),
        ],
        ..spec("pulse", 24, 0)
    },
    Spec {
        y: &[
            (0, 0.0),
            (8, 180.0),
            (12, 125.0),
            (16, 180.0),
            (19, 158.0),
            (22, 180.0),
        ],
        ..spec("drop-bounce", 23, 0)
    },
    Spec {
        x: &[
            (0, 0.0),
            (2, -12.0),
            (4, 12.0),
            (6, -10.0),
            (8, 10.0),
            (10, -5.0),
            (12, 5.0),
            (13, 0.0),
        ],
        ..spec("shake", 14, 0)
    },
    Spec {
        rotation: &[
            (0, 0.0),
            (3, 15.0),
            (6, -12.0),
            (9, 8.0),
            (12, -5.0),
            (15, 2.0),
            (17, 0.0),
        ],
        ..spec("wobble", 18, 0)
    },
];

fn num(v: f64) -> String {
    crate::motion::num(v)
}

fn property(id: &str, keys: &[(u32, f64)], eased: bool) -> String {
    let mut s = format!(
        "<Property{} enabled=\"1\" id=\"{id}\" ignoreTimeMap=\"0\" readonly=\"0\" visible=\"1\">",
        if eased { " TimeMapIndex=\"1\"" } else { "" }
    );
    for (f, v) in keys {
        let v = num(*v);
        s.push_str(&format!(
            "<Keyframe anchor=\"0,{v}\" next=\"0,{v}\" previous=\"0,{v}\" roving=\"0\" timevalue=\"{}\"/>",
            f * 1000
        ));
    }
    s.push_str("</Property>");
    s
}

fn xml(p: &Spec) -> String {
    let eased = p.ease != 0;
    let or = |k: Keys, d: f64| {
        if k.is_empty() {
            vec![(0, d)]
        } else {
            k.to_vec()
        }
    };
    let mut s = format!(
        "<AnimationCore TimeScale=\"24000\" Version=\"1\" duration=\"{}\"><TimeMap strength=\"0\" type=\"Quadratic\"/>",
        p.frames * 1000
    );
    if eased {
        s.push_str(&format!(
            "<TimeMap strength=\"{}\" type=\"Quadratic\"/>",
            p.ease
        ));
    }
    s.push_str(&format!(
        "<metadata><names><name langID=\"en_US\" value=\"{}\"/></names><Settings orientToPath=\"0\" xformPtXOffsetPct=\"0.5\" xformPtYOffsetPct=\"0.5\" xformPtZOffsetPixels=\"0\"/></metadata>",
        p.name
    ));
    s.push_str("<PropertyContainer id=\"headContainer\"><PropertyContainer id=\"Basic_Motion\">");
    s.push_str(&property(
        "Motion_X",
        &or(p.x, 0.0),
        eased && !p.x.is_empty(),
    ));
    s.push_str(&property(
        "Motion_Y",
        &or(p.y, 0.0),
        eased && !p.y.is_empty(),
    ));
    s.push_str(&property(
        "Rotation_Z",
        &or(p.rotation, 0.0),
        eased && !p.rotation.is_empty(),
    ));
    s.push_str("</PropertyContainer><PropertyContainer id=\"Transformation\">");
    s.push_str(&property("Skew_X", &[(0, 0.0)], false));
    s.push_str(&property("Skew_Y", &[(0, 0.0)], false));
    s.push_str(&property(
        "Scale_X",
        &or(p.scale, 100.0),
        eased && !p.scale.is_empty(),
    ));
    s.push_str(&property(
        "Scale_Y",
        &or(p.scale, 100.0),
        eased && !p.scale.is_empty(),
    ));
    s.push_str("</PropertyContainer><PropertyContainer id=\"Colors\">");
    if !p.alpha.is_empty() {
        s.push_str("<PropertyContainer id=\"Alpha_ColorXform\">");
        s.push_str(&property("Alpha_Amount", p.alpha, eased));
        s.push_str("</PropertyContainer>");
    }
    s.push_str("</PropertyContainer><PropertyContainer id=\"Filters\">");
    if !p.blur.is_empty() {
        s.push_str("<PropertyContainer id=\"Blur_Filter\">");
        s.push_str(&property("Blur_BlurX", p.blur, eased));
        s.push_str(&property("Blur_BlurY", p.blur, eased));
        s.push_str("<Property enabled=\"1\" id=\"Blur_Quality\" readonly=\"0\" value=\"1\" visible=\"1\"/></PropertyContainer>");
    }
    s.push_str("</PropertyContainer></PropertyContainer></AnimationCore>");
    s
}

/// The built-in presets: (name, `<AnimationCore>` XML).
pub fn all() -> Vec<(&'static str, String)> {
    SPECS.iter().map(|p| (p.name, xml(p))).collect()
}

/// One built-in preset's XML.
pub fn get(name: &str) -> Option<String> {
    SPECS.iter().find(|p| p.name == name).map(xml)
}

#[cfg(test)]
mod tests {
    #[test]
    fn presets_parse_as_motions() {
        for (name, x) in super::all() {
            let e = ide_xfl::xml::parse(x.as_bytes()).unwrap_or_else(|e| panic!("{name}: {e}"));
            let m = ide_tween::motion::parse(&e).unwrap_or_else(|| panic!("{name}: not a motion"));
            assert!(m.duration >= 12.0, "{name}");
        }
    }

    #[test]
    fn presets_end_where_they_say() {
        let near = |v: Option<f64>, want: f64| {
            let v = v.unwrap();
            assert!((v - want).abs() < 1e-6, "{v} != {want}");
        };
        let m = |n: &str| {
            let x = super::get(n).unwrap();
            ide_tween::motion::parse(&ide_xfl::xml::parse(x.as_bytes()).unwrap()).unwrap()
        };
        let fade = m("fade-in");
        near(fade.value("Alpha_Amount", 0.0), 0.0);
        near(fade.value("Alpha_Amount", 11.0), 100.0);
        let slide = m("slide-in-left");
        near(slide.value("Motion_X", 14.0), 250.0);
        let x7 = slide.value("Motion_X", 7.0).unwrap();
        assert!(x7 > 125.0, "eases out: {x7}");
        near(m("zoom-in").value("Scale_X", 11.0), 100.0);
        near(m("blur-in").value("Blur_BlurX", 11.0), 0.0);
        near(m("spin").value("Rotation_Z", 23.0), 360.0);
    }
}
