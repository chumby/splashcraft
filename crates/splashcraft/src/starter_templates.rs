//! SplashCraft's own starter templates for File ▸ New ▸ Templates, listed beside the settings
//! folder's `Templates` (legacy 5.5's own can be copied there). Each is made here as an legacy 5.5
//! document: [`Document::new_document`] for its type (Publish Settings, stage) with its own
//! `DOMDocument.xml` and library symbols, written as XFL text.
//!
//! - **Banners**: the IAB's standard ad sizes, each with a background and border, a
//!   placeholder message and a full-size click area that opens the ad server's `clickTAG`.
//! - **Screens**: empty documents of common screen sizes (AIR for Android and iOS too),
//!   with actions, content and background layers.
//! - **Animation**: a classic tween with easing, a bouncing ball in ActionScript, a button
//!   with Up, Over, Down and Hit states.
//! - **Presentations**: slides, one a frame, stepped with the arrow keys or a click.
//!
//! The New Document dialog lists them by [`all`] and makes one with [`build`]; a template's
//! path is `builtin:<category>/<name>` ([`PREFIX`]).

use ide_model::Document;
use ide_model::document::{DocKind, NewDocument};

/// The path prefix of a built-in template.
pub const PREFIX: &str = "builtin:";

/// One starter template.
#[derive(Debug, Clone, PartialEq)]
pub struct Starter {
    pub category: &'static str,
    pub name: String,
    kind: DocKind,
    width: f64,
    height: f64,
    frame_rate: f64,
    background: &'static str,
    description: String,
    content: Content,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Content {
    Banner,
    Blank,
    ClassicTween,
    BouncingBall,
    ButtonStates,
    Slides,
}

impl Starter {
    /// Its path in the dialog (`builtin:Banners/300 x 250 Medium Rectangle`).
    pub fn path(&self) -> String {
        format!("{PREFIX}{}/{}", self.category, self.name)
    }
}

/// The IAB's standard ad units: size and name.
const BANNERS: &[(u32, u32, &str)] = &[
    (300, 250, "Medium Rectangle"),
    (728, 90, "Leaderboard"),
    (160, 600, "Wide Skyscraper"),
    (300, 600, "Half Page"),
    (320, 50, "Mobile Banner"),
    (468, 60, "Full Banner"),
    (250, 250, "Square"),
    (970, 250, "Billboard"),
];

/// Screen sizes: size, name, document type.
const SCREENS: &[(u32, u32, &str, DocKind)] = &[
    (1280, 720, "HD 720p", DocKind::ActionScript3),
    (1920, 1080, "Full HD 1080p", DocKind::ActionScript3),
    (1024, 768, "XGA", DocKind::ActionScript3),
    (800, 600, "SVGA", DocKind::ActionScript3),
    (800, 480, "Android (AIR)", DocKind::AirAndroid),
    (960, 640, "iPhone (AIR)", DocKind::AirIos),
];

/// Every starter template, by category then name.
pub fn all() -> Vec<Starter> {
    let mut v = Vec::new();
    for &(w, h, name) in BANNERS {
        v.push(Starter {
            category: "Banners",
            name: format!("{w} x {h} {name}"),
            kind: DocKind::ActionScript3,
            width: f64::from(w),
            height: f64::from(h),
            frame_rate: 24.0,
            background: "#FFFFFF",
            description: format!(
                "A {w} x {h} {name} ad (IAB standard size). The click area opens the address \
                 the ad server passes as clickTAG; put the ad's artwork on the content layer."
            ),
            content: Content::Banner,
        });
    }
    for &(w, h, name, kind) in SCREENS {
        v.push(Starter {
            category: "Screens",
            name: format!("{w} x {h} {name}"),
            kind,
            width: f64::from(w),
            height: f64::from(h),
            frame_rate: if kind == DocKind::ActionScript3 {
                30.0
            } else {
                24.0
            },
            background: "#FFFFFF",
            description: format!(
                "An empty {w} x {h} document with actions, content and background layers."
            ),
            content: Content::Blank,
        });
    }
    let animation = |name: &str, content, description: &str| Starter {
        category: "Animation",
        name: name.to_owned(),
        kind: DocKind::ActionScript3,
        width: 550.0,
        height: 400.0,
        frame_rate: 24.0,
        background: "#FFFFFF",
        description: description.to_owned(),
        content,
    };
    v.push(animation(
        "Classic Tween",
        Content::ClassicTween,
        "A movie clip moved across the stage by a classic motion tween that eases out. Change \
         either keyframe's instance, or the tween's easing in the Properties panel.",
    ));
    v.push(animation(
        "Bouncing Ball",
        Content::BouncingBall,
        "A ball movie clip (instance name ball) moved by ActionScript 3.0 on every frame: it \
         falls, bounces off the bottom and turns at the sides.",
    ));
    v.push(animation(
        "Button States",
        Content::ButtonStates,
        "A button symbol with Up, Over, Down and Hit frames, and a click handler in \
         ActionScript 3.0 that writes to the Output panel.",
    ));
    v.push(Starter {
        category: "Presentations",
        name: "Slides".to_owned(),
        kind: DocKind::ActionScript3,
        width: 1280.0,
        height: 720.0,
        frame_rate: 24.0,
        background: "#FFFFFF",
        description: "A presentation of three slides, one a frame. The right arrow, space or a \
                      click shows the next slide, the left arrow the previous one."
            .to_owned(),
        content: Content::Slides,
    });
    v
}

/// The starter at `path` (`builtin:…`), made as a new document; `None` if there is none.
pub fn build(path: &str) -> Option<Document> {
    let s = all().into_iter().find(|s| s.path() == path)?;
    let n = NewDocument {
        kind: s.kind,
        width: s.width,
        height: s.height,
        frame_rate: s.frame_rate,
        background_color: s.background.to_owned(),
        ..NewDocument::of(s.kind)
    };
    let base = Document::new_document(&s.name, &n);
    let mut x = base.save();
    let (timeline, symbols) = content(&s);
    let includes: String = symbols
        .iter()
        .map(|(name, _)| {
            format!("\n          <Include href=\"{name}.xml\" loadImmediate=\"false\"/>")
        })
        .collect();
    let symbols_xml = if includes.is_empty() {
        String::new()
    } else {
        format!("\n     <symbols>{includes}\n     </symbols>")
    };
    let dom = format!(
        "<DOMDocument xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" \
         xmlns=\"http://ns.adobe.com/xfl/2008/\" width=\"{w}\" height=\"{h}\" \
         frameRate=\"{fps}\" backgroundColor=\"{bg}\" currentTimeline=\"1\" xflVersion=\"2.1\" \
         creatorInfo=\"SplashCraft\" templateDescription=\"{desc}\">{symbols_xml}\
         \n     <timelines>\n{timeline}\n     </timelines>{pd}\n</DOMDocument>",
        w = num(s.width),
        h = num(s.height),
        fps = num(s.frame_rate),
        bg = s.background,
        desc = escape(&s.description),
        pd = if s.kind == DocKind::AirIos {
            "\n     <persistentData>\n          <PD n=\"com.adobe.flash.anemoi.output.type\" v=\"ipa\"/>\n     </persistentData>"
        } else {
            ""
        },
    );
    x.files
        .insert("DOMDocument.xml".into(), dom.into_bytes().into());
    for (name, xml) in symbols {
        x.files
            .insert(format!("LIBRARY/{name}.xml"), xml.into_bytes().into());
    }
    Document::load(&x).ok()
}

fn num(v: f64) -> String {
    if v.fract() == 0.0 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// A layer of keyframes (`(index, duration, attributes, inner XML)`).
fn layer(name: &str, color: &str, frames: &[(u32, u32, String, String)]) -> String {
    let frames: String = frames
        .iter()
        .map(|(i, d, attrs, inner)| {
            let d = if *d > 1 {
                format!(" duration=\"{d}\"")
            } else {
                String::new()
            };
            format!(
                "\n                    <DOMFrame index=\"{i}\"{d} keyMode=\"9728\"{attrs}>{inner}\n                    </DOMFrame>"
            )
        })
        .collect();
    format!(
        "\n               <DOMLayer name=\"{name}\" color=\"{color}\" autoNamed=\"false\">\n                    <frames>{frames}\n                    </frames>\n               </DOMLayer>"
    )
}

fn timeline(name: &str, layers: &[String]) -> String {
    format!(
        "          <DOMTimeline name=\"{name}\">\n               <layers>{}\n               </layers>\n          </DOMTimeline>",
        layers.concat()
    )
}

fn elements(inner: &str) -> String {
    format!("\n                         <elements>{inner}\n                         </elements>")
}

fn script(code: &str) -> String {
    format!(
        "\n                         <Actionscript>\n                              <script><![CDATA[{code}]]></script>\n                         </Actionscript>"
    )
}

/// A shape: fill (`#RRGGBB`, or none), stroke (`#RRGGBB`, 1 px), and its edges.
fn shape(fill: Option<&str>, stroke: Option<&str>, edges: &str) -> String {
    let fills = fill.map_or(String::new(), |c| {
        format!("<fills><FillStyle index=\"1\"><SolidColor color=\"{c}\"/></FillStyle></fills>")
    });
    let strokes = stroke.map_or(String::new(), |c| {
        format!(
            "<strokes><StrokeStyle index=\"1\"><SolidStroke scaleMode=\"normal\"><fill><SolidColor color=\"{c}\"/></fill></SolidStroke></StrokeStyle></strokes>"
        )
    });
    let f1 = if fill.is_some() {
        " fillStyle1=\"1\""
    } else {
        ""
    };
    let s1 = if stroke.is_some() {
        " strokeStyle=\"1\""
    } else {
        ""
    };
    format!(
        "\n                              <DOMShape>{fills}{strokes}<edges><Edge{f1}{s1} edges=\"{edges}\"/></edges></DOMShape>"
    )
}

/// A rectangle's edges (pixels), clockwise.
fn rect(x: f64, y: f64, w: f64, h: f64) -> String {
    let t = |v: f64| num((v * 20.0).round());
    let (x0, y0, x1, y1) = (t(x), t(y), t(x + w), t(y + h));
    format!("!{x0} {y0}|{x1} {y0}|{x1} {y1}|{x0} {y1}|{x0} {y0}")
}

/// A circle's edges (pixels): eight quadratic curves, as legacy 5.5 draws ovals.
fn circle(cx: f64, cy: f64, r: f64) -> String {
    let t = |v: f64| num((v * 20.0).round());
    let k = r / (std::f64::consts::PI / 8.0).cos();
    let mut s = format!("!{} {}", t(cx + r), t(cy));
    for i in 0..8 {
        let a0 = f64::from(i) * std::f64::consts::FRAC_PI_4;
        let (am, a1) = (
            a0 + std::f64::consts::PI / 8.0,
            a0 + std::f64::consts::FRAC_PI_4,
        );
        s.push_str(&format!(
            "[{} {} {} {}",
            t(cx + k * am.cos()),
            t(cy + k * am.sin()),
            t(cx + r * a1.cos()),
            t(cy + r * a1.sin())
        ));
    }
    s
}

/// Static text in a device font, centred in a box `w` wide whose top-left is (x, y).
fn text(x: f64, y: f64, w: f64, size: f64, color: &str, bold: bool, chars: &str) -> String {
    let face = "_sans";
    let b = if bold { " bold=\"true\"" } else { "" };
    format!(
        "\n                              <DOMStaticText fontRenderingMode=\"device\" width=\"{w}\" height=\"{h}\" isSelectable=\"false\"><matrix><Matrix tx=\"{x}\" ty=\"{y}\"/></matrix><textRuns><DOMTextRun><characters>{c}</characters><textAttrs><DOMTextAttrs alignment=\"center\" aliasText=\"false\" size=\"{size}\" face=\"{face}\" fillColor=\"{color}\"{b}/></textAttrs></DOMTextRun></textRuns></DOMStaticText>",
        w = num(w),
        h = num((size * 1.2).round()),
        x = num(x),
        y = num(y),
        size = num(size),
        c = escape(chars),
    )
}

/// An instance of library symbol `symbol` at (x, y), named `name` if given.
fn instance(symbol: &str, kind: &str, name: Option<&str>, x: f64, y: f64) -> String {
    let n = name.map_or(String::new(), |n| format!(" name=\"{n}\""));
    let t = if kind == "movie clip" {
        String::new()
    } else {
        format!(" symbolType=\"{kind}\"")
    };
    format!(
        "\n                              <DOMSymbolInstance libraryItemName=\"{symbol}\"{t}{n}><matrix><Matrix tx=\"{x}\" ty=\"{y}\"/></matrix></DOMSymbolInstance>",
        x = num(x),
        y = num(y)
    )
}

/// A library symbol's file.
fn symbol(name: &str, kind: &str, layers: &[String]) -> String {
    let t = if kind == "movie clip" {
        String::new()
    } else {
        format!(" symbolType=\"{kind}\"")
    };
    format!(
        "<DOMSymbolItem xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xmlns=\"http://ns.adobe.com/xfl/2008/\" name=\"{name}\"{t}>\n     <timeline>\n{}\n     </timeline>\n</DOMSymbolItem>",
        timeline(name, layers)
    )
}

const BANNER_SCRIPT: &str = r#"
import flash.events.MouseEvent;
import flash.net.URLRequest;
import flash.net.navigateToURL;

// Where a click goes: the address the ad server passes as clickTAG (a placeholder when
// the ad is played on its own).
var clickTag:String = loaderInfo.parameters.clickTAG || "https://www.example.com/";

click_btn.addEventListener(MouseEvent.CLICK, function (event:MouseEvent):void {
	navigateToURL(new URLRequest(clickTag), "_blank");
});
"#;

const BOUNCE_SCRIPT: &str = r#"
import flash.events.Event;

// Pixels a frame, and what gravity and each bounce do to them.
var vx:Number = 5;
var vy:Number = 0;
var gravity:Number = 0.8;
var bounce:Number = -0.85;

addEventListener(Event.ENTER_FRAME, function (event:Event):void {
	vy += gravity;
	ball.x += vx;
	ball.y += vy;
	var r:Number = ball.width / 2;
	if (ball.y > stage.stageHeight - r) {
		ball.y = stage.stageHeight - r;
		vy *= bounce;
	}
	if (ball.x > stage.stageWidth - r || ball.x < r) {
		vx = -vx;
	}
});
"#;

const BUTTON_SCRIPT: &str = r#"
import flash.events.MouseEvent;

start_btn.addEventListener(MouseEvent.CLICK, function (event:MouseEvent):void {
	trace("The button was clicked.");
});
"#;

const SLIDES_SCRIPT: &str = r#"
import flash.events.KeyboardEvent;
import flash.events.MouseEvent;
import flash.ui.Keyboard;

stop();

// Set up once (this frame runs again whenever the first slide is shown).
if (!ready) {
	ready = true;
	stage.addEventListener(KeyboardEvent.KEY_DOWN, function (event:KeyboardEvent):void {
		if (event.keyCode == Keyboard.RIGHT || event.keyCode == Keyboard.SPACE) {
			nextSlide();
		} else if (event.keyCode == Keyboard.LEFT) {
			previousSlide();
		}
	});
	stage.addEventListener(MouseEvent.CLICK, function (event:MouseEvent):void {
		nextSlide();
	});
}
var ready:Boolean;

function nextSlide():void {
	if (currentFrame < totalFrames) {
		nextFrame();
	}
}

function previousSlide():void {
	if (currentFrame > 1) {
		prevFrame();
	}
}
"#;

/// A template's main timeline and its library symbols (name, file).
fn content(s: &Starter) -> (String, Vec<(String, String)>) {
    let (w, h) = (s.width, s.height);
    match s.content {
        Content::Blank => (
            timeline(
                "Scene 1",
                &[
                    layer("actions", "#FF4FFF", &[(0, 1, String::new(), elements(""))]),
                    layer("content", "#4FFF4F", &[(0, 1, String::new(), elements(""))]),
                    layer(
                        "background",
                        "#4F80FF",
                        &[(0, 1, String::new(), elements(""))],
                    ),
                ],
            ),
            Vec::new(),
        ),
        Content::Banner => {
            let size = (h / 5.0).clamp(10.0, 28.0).min(w / 12.0).max(10.0);
            let area = symbol(
                "Click Area",
                "button",
                &[layer(
                    "hit area",
                    "#FF4F4F",
                    &[
                        (0, 3, String::new(), elements("")),
                        (
                            3,
                            1,
                            String::new(),
                            elements(&shape(Some("#0099FF"), None, &rect(0.0, 0.0, w, h))),
                        ),
                    ],
                )],
            );
            (
                timeline(
                    "Scene 1",
                    &[
                        layer(
                            "actions",
                            "#FF4FFF",
                            &[(
                                0,
                                1,
                                String::new(),
                                format!("{}{}", script(BANNER_SCRIPT), elements("")),
                            )],
                        ),
                        layer(
                            "click area",
                            "#FF4F4F",
                            &[(
                                0,
                                1,
                                String::new(),
                                elements(&instance(
                                    "Click Area",
                                    "button",
                                    Some("click_btn"),
                                    0.0,
                                    0.0,
                                )),
                            )],
                        ),
                        layer(
                            "content",
                            "#4FFF4F",
                            &[(
                                0,
                                1,
                                String::new(),
                                elements(&text(
                                    0.0,
                                    (h - size * 1.2) / 2.0,
                                    w,
                                    size,
                                    "#333333",
                                    true,
                                    "Your message here",
                                )),
                            )],
                        ),
                        layer(
                            "background",
                            "#4F80FF",
                            &[(
                                0,
                                1,
                                String::new(),
                                elements(&shape(
                                    Some("#F2F2F2"),
                                    Some("#999999"),
                                    &rect(0.5, 0.5, w - 1.0, h - 1.0),
                                )),
                            )],
                        ),
                    ],
                ),
                vec![("Click Area".into(), area)],
            )
        }
        Content::ClassicTween | Content::BouncingBall => {
            let ball = symbol(
                "Ball",
                "movie clip",
                &[layer(
                    "ball",
                    "#4FFF4F",
                    &[(
                        0,
                        1,
                        String::new(),
                        elements(&shape(Some("#FF6600"), None, &circle(0.0, 0.0, 30.0))),
                    )],
                )],
            );
            let main = if s.content == Content::ClassicTween {
                vec![layer(
                    "ball",
                    "#4FFF4F",
                    &[
                        (
                            0,
                            24,
                            " tweenType=\"motion\" motionTweenSnap=\"true\" acceleration=\"100\""
                                .into(),
                            elements(&instance("Ball", "movie clip", None, 60.0, h / 2.0)),
                        ),
                        (
                            24,
                            1,
                            String::new(),
                            elements(&instance("Ball", "movie clip", None, w - 60.0, h / 2.0)),
                        ),
                    ],
                )]
            } else {
                vec![
                    layer(
                        "actions",
                        "#FF4FFF",
                        &[(
                            0,
                            1,
                            String::new(),
                            format!("{}{}", script(BOUNCE_SCRIPT), elements("")),
                        )],
                    ),
                    layer(
                        "ball",
                        "#4FFF4F",
                        &[(
                            0,
                            1,
                            String::new(),
                            elements(&instance("Ball", "movie clip", Some("ball"), 60.0, 60.0)),
                        )],
                    ),
                ]
            };
            (timeline("Scene 1", &main), vec![("Ball".into(), ball)])
        }
        Content::ButtonStates => {
            let (bw, bh) = (160.0, 50.0);
            let face = |fill: &str| {
                elements(&shape(
                    Some(fill),
                    Some("#333333"),
                    &rect(-bw / 2.0, -bh / 2.0, bw, bh),
                ))
            };
            let button = symbol(
                "Start Button",
                "button",
                &[
                    layer(
                        "label",
                        "#FF4FFF",
                        &[(
                            0,
                            3,
                            String::new(),
                            elements(&text(-bw / 2.0, -11.0, bw, 18.0, "#FFFFFF", true, "Start")),
                        )],
                    ),
                    layer(
                        "face",
                        "#4FFF4F",
                        &[
                            (0, 1, String::new(), face("#3366CC")),
                            (1, 1, String::new(), face("#4D80E6")),
                            (2, 1, String::new(), face("#1F4D99")),
                            (3, 1, String::new(), face("#000000")),
                        ],
                    ),
                ],
            );
            (
                timeline(
                    "Scene 1",
                    &[
                        layer(
                            "actions",
                            "#FF4FFF",
                            &[(
                                0,
                                1,
                                String::new(),
                                format!("{}{}", script(BUTTON_SCRIPT), elements("")),
                            )],
                        ),
                        layer(
                            "button",
                            "#4FFF4F",
                            &[(
                                0,
                                1,
                                String::new(),
                                elements(&instance(
                                    "Start Button",
                                    "button",
                                    Some("start_btn"),
                                    w / 2.0,
                                    h / 2.0,
                                )),
                            )],
                        ),
                    ],
                ),
                vec![("Start Button".into(), button)],
            )
        }
        Content::Slides => {
            let slides = [
                (
                    "Title of the presentation",
                    "Click or press the right arrow to go on",
                ),
                ("Second slide", "Put each slide's content on its own frame"),
                ("Last slide", "The left arrow goes back"),
            ];
            let titles: Vec<(u32, u32, String, String)> = slides
                .iter()
                .enumerate()
                .map(|(i, (title, sub))| {
                    (
                        i as u32,
                        1,
                        String::new(),
                        elements(&format!(
                            "{}{}",
                            text(0.0, h * 0.35, w, 60.0, "#222222", true, title),
                            text(0.0, h * 0.35 + 100.0, w, 28.0, "#666666", false, sub)
                        )),
                    )
                })
                .collect();
            let n = slides.len() as u32;
            (
                timeline(
                    "Scene 1",
                    &[
                        layer(
                            "actions",
                            "#FF4FFF",
                            &[(
                                0,
                                n,
                                String::new(),
                                format!("{}{}", script(SLIDES_SCRIPT), elements("")),
                            )],
                        ),
                        layer("slides", "#4FFF4F", &titles),
                        layer(
                            "background",
                            "#4F80FF",
                            &[(
                                0,
                                n,
                                String::new(),
                                elements(&format!(
                                    "{}{}",
                                    shape(Some("#F5F5F0"), None, &rect(0.0, 0.0, w, h)),
                                    shape(Some("#3366CC"), None, &rect(0.0, h - 12.0, w, 12.0))
                                )),
                            )],
                        ),
                    ],
                ),
                Vec::new(),
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every starter makes a document of its size and type, with its description, its
    /// symbols, and scripts where it has them.
    #[test]
    fn every_starter_builds() {
        let all = all();
        assert!(all.len() >= 18);
        for s in &all {
            let doc = build(&s.path()).unwrap_or_else(|| panic!("{}", s.name));
            assert_eq!(doc.dom.width(), s.width, "{}", s.name);
            assert_eq!(doc.dom.height(), s.height, "{}", s.name);
            assert_eq!(
                doc.dom.template_description.as_deref(),
                Some(s.description.as_str())
            );
            let tl = doc.scenes().next().unwrap();
            assert!(tl.layers.iter().flat_map(|l| l.iter()).count() >= 1);
            if matches!(
                s.content,
                Content::Banner
                    | Content::ButtonStates
                    | Content::ClassicTween
                    | Content::BouncingBall
            ) {
                assert_eq!(doc.symbols.len(), 1, "{}", s.name);
            }
            let scripted = tl
                .layers
                .iter()
                .flat_map(|l| l.iter())
                .flat_map(|l| l.frames.iter().flat_map(|f| f.iter()))
                .any(|f| f.script().is_some_and(|s| !s.is_empty()));
            assert_eq!(
                scripted,
                !matches!(s.content, Content::Blank | Content::ClassicTween),
                "{}",
                s.name
            );
        }
        assert!(build("builtin:Banners/nothing").is_none());
    }
}
