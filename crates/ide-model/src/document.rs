//! A whole document: `DOMDocument.xml`, the symbol files and everything else in the package.

use crate::attrs;
use crate::library::{Include, LibItem, SymbolItem};
use crate::node::{List, XmlNode, opt_list};
use crate::timeline::Timeline;
use crate::xmlmap::{R, W};
use ide_xfl::Shared;
use ide_xfl::XflFiles;
use ide_xfl::xml::{self, Element, XmlDoc, XmlStyle};
use std::collections::BTreeMap;

attrs! {
    /// `<DOMDocument>`: document settings and the lists of library items and scenes.
    /// In the order legacy 5.5 writes them (loaded documents keep their own).
    pub struct DomDocument {
        background_color: String = "backgroundColor",
        grid_color: String = "gridColor",
        guides_color: String = "guidesColor",
        width: f64 = "width",
        height: f64 = "height",
        frame_rate: f64 = "frameRate",
        current_timeline: u32 = "currentTimeline",
        xfl_version: String = "xflVersion",
        creator_info: String = "creatorInfo",
        platform: String = "platform",
        version_info: String = "versionInfo",
        major_version: u32 = "majorVersion",
        minor_version: u32 = "minorVersion",
        build_number: u32 = "buildNumber",
        // The Library's Runtime Shared Library URL….
        shared_library_url: String = "sharedLibraryURL",
        // Kept as text: legacy 5.5 writes 15 significant digits (`format_angle`).
        view_angle_3d: String = "viewAngle3D",
        // The 3D vanishing point (default the stage's centre).
        vanishing_point_3d_x: f64 = "vanishingPoint3DX",
        vanishing_point_3d_y: f64 = "vanishingPoint3DY",
        ruler_unit_type: String = "rulerUnitType",
        // A document made from a template (File ▸ New ▸ Templates, Save as Template).
        template_filename: String = "templateFilename",
        template_description: String = "templateDescription",
        grid_spacing_x: f64 = "gridSpacingX",
        grid_spacing_y: f64 = "gridSpacingY",
        grid_snap_to: bool = "gridSnapTo",
        guides_visible: bool = "guidesVisible",
        guides_snap_to: bool = "guidesSnapTo",
        grid_visible: bool = "gridVisible",
        ruler_visible: bool = "rulerVisible",
        pixel_snap: bool = "pixelSnap",
        // Edit Grid…'s Snap accuracy ("Always snap"; Normal not written).
        grid_snap_accuracy: String = "gridSnapAccuracy",
        // View ▸ Guides ▸ Lock Guides and Edit Guides…'s accuracy, View ▸ Snapping ▸ Snap Align and
        // Edit Snapping…'s advanced settings, in legacy 5.5's order.
        guides_locked: bool = "guidesLocked",
        guides_snap_accuracy: String = "guidesSnapAccuracy",
        snap_align: bool = "snapAlign",
        snap_align_horizontal_center: bool = "snapAlignHorizontalCenter",
        snap_align_vertical_center: bool = "snapAlignVerticalCenter",
        snap_align_border_spacing: f64 = "snapAlignBorderSpacing",
        snap_align_horizontal_spacing: f64 = "snapAlignHorizontalSpacing",
        snap_align_vertical_spacing: f64 = "snapAlignVerticalSpacing",
        objects_snap_to: bool = "objectsSnapTo",
        // The Strings panel's settings, in legacy 5.5's order.
        has_language_panel_data: bool = "hasLanguagePanelData",
        language_available_index: u32 = "languageAvailableIndex",
        language_available_list: String = "languageAvailableList",
        language_url: String = "languageURL",
        language_default: String = "languageDefault",
        language_for_stage: String = "languageForStage",
        language_auto_detect: bool = "languageAutoDetect",
        language_string_replace_method: String = "languageStringReplaceMethod",
        next_scene_identifier: u32 = "nextSceneIdentifier",
        play_options_play_loop: bool = "playOptionsPlayLoop",
        play_options_play_pages: bool = "playOptionsPlayPages",
        play_options_play_frame_actions: bool = "playOptionsPlayFrameActions",
        auto_save_enabled: bool = "autoSaveEnabled",
        // Written when not 10.
        auto_save_interval_minutes: u32 = "autoSaveIntervalMinutes",
        // Legacy 5.5 asked to save an untitled document so that Auto-Save could.
        auto_save_has_prompted: bool = "autoSaveHasPrompted",
        // Accessibility.
        acc_name: String = "accName",
        description: String = "description",
        silent: bool = "silent",
        force_simple: bool = "forceSimple",
        auto_labeling: bool = "autoLabeling",
        has_accessible_data: bool = "hasAccessibleData",
    }
    children {
        folders: Option<List<LibItem>>,
        fonts: Option<List<LibItem>>,
        media: Option<List<LibItem>>,
        symbols: Option<List<Include>>,
        timelines: Option<List<Timeline>>,
    }
}

impl XmlNode for DomDocument {
    fn accepts(name: &str) -> bool {
        name == "DOMDocument"
    }
    fn from_xml(e: &Element) -> Self {
        let mut s = Self::default();
        let mut r = R::new(e);
        s.read_attrs(&mut r);
        s.folders = opt_list(&mut r, "folders");
        s.fonts = opt_list(&mut r, "fonts");
        s.media = opt_list(&mut r, "media");
        s.symbols = opt_list(&mut r, "symbols");
        s.timelines = opt_list(&mut r, "timelines");
        (s.meta, s.extra) = r.finish();
        s
    }
    fn to_xml(&self) -> Element {
        let mut w = W::new("DOMDocument", &self.meta);
        self.write_attrs(&mut w);
        for l in [&self.folders, &self.fonts, &self.media]
            .into_iter()
            .flatten()
        {
            w.child(l.write());
        }
        if let Some(l) = &self.symbols {
            w.child(l.write());
        }
        if let Some(l) = &self.timelines {
            w.child(l.write());
        }
        w.finish(&self.extra)
    }
}

impl DomDocument {
    /// Width with legacy 5.5's default (550).
    pub fn width(&self) -> f64 {
        self.width.unwrap_or(550.0)
    }
    /// Height with legacy 5.5's default (400).
    pub fn height(&self) -> f64 {
        self.height.unwrap_or(400.0)
    }
    /// Frame rate with legacy 5.5's default (24 in legacy 5.5; older documents always store it).
    pub fn frame_rate(&self) -> f64 {
        self.frame_rate.unwrap_or(24.0)
    }
    pub fn background_color(&self) -> &str {
        self.background_color.as_deref().unwrap_or("#FFFFFF")
    }
    /// Grid spacing in pixels (10 × 10 by default).
    pub fn grid_spacing(&self) -> (f64, f64) {
        (
            self.grid_spacing_x.unwrap_or(10.0),
            self.grid_spacing_y.unwrap_or(10.0),
        )
    }
    /// The grid's colour (legacy 5.5's default `#949494`, which it doesn't write).
    pub fn grid_color(&self) -> &str {
        self.grid_color.as_deref().unwrap_or("#949494")
    }
    /// The ruler units' index in `RULER_UNITS` (Pixels when unset or unknown).
    pub fn ruler_units(&self) -> usize {
        let t = self.ruler_unit_type.as_deref();
        RULER_UNITS
            .iter()
            .position(|u| u.1.is_some() && u.1 == t)
            .unwrap_or(RULER_UNITS.len() - 1)
    }
    /// Auto-Save's interval in minutes (10 by default).
    pub fn auto_save_minutes(&self) -> u32 {
        self.auto_save_interval_minutes.unwrap_or(10)
    }
    /// The 3D perspective angle in degrees (55 by default).
    pub fn view_angle_3d(&self) -> f64 {
        self.view_angle_3d
            .as_deref()
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(DEFAULT_VIEW_ANGLE)
    }
    /// Sets the stage width the way legacy 5.5 does with "Adjust 3D Perspective Angle to preserve
    /// current stage projection" (always on in New Document): the focal length stays, so the angle
    /// follows the width. The default angle isn't written.
    pub fn set_width_keeping_projection(&mut self, width: f64) {
        let angle = view_angle_for_width(self.width(), self.view_angle_3d(), width);
        self.width = (width != 550.0).then_some(width);
        // The written angle has 15 digits, so a round trip back to 550 can miss 55 by 1e-13; legacy
        // 5.5 keeps the full double and comes back to its default.
        self.view_angle_3d =
            ((angle - DEFAULT_VIEW_ANGLE).abs() > 1e-9).then(|| format_angle(angle));
    }
    /// The 3D vanishing point (the stage's centre unless set).
    pub fn vanishing_point_3d(&self) -> (f64, f64) {
        (
            self.vanishing_point_3d_x.unwrap_or(self.width() / 2.0),
            self.vanishing_point_3d_y.unwrap_or(self.height() / 2.0),
        )
    }
    /// The document's 3D perspective.
    pub fn perspective(&self) -> crate::three_d::Perspective {
        crate::three_d::Perspective::new(
            self.width(),
            self.view_angle_3d(),
            self.vanishing_point_3d(),
        )
    }
    /// Snap to Objects: on unless `objectsSnapTo="false"`.
    pub fn objects_snap(&self) -> bool {
        self.objects_snap_to != Some(false)
    }
}

/// Legacy 5.5's 3D perspective angle for a 550-pixel stage.
pub const DEFAULT_VIEW_ANGLE: f64 = 55.0;

/// The perspective angle that keeps the focal length of `angle` at `width` for a stage `new_width`
/// wide. Legacy 5.5 works in doubles but with π rounded to a float (240, 320, 480, 550.05, 550.9,
/// 551, 600 and 728 wide all match to the last digit).
pub fn view_angle_for_width(width: f64, angle: f64, new_width: f64) -> f64 {
    let pi = f64::from(std::f32::consts::PI);
    if new_width == width {
        return angle;
    }
    let focal = (width / 2.0) / (angle / 2.0 * pi / 180.0).tan();
    2.0 * ((new_width / 2.0) / focal).atan() * 180.0 / pi
}

/// An angle as legacy 5.5 writes `viewAngle3D`: 15 significant digits, trailing zeros dropped (C's
/// `%.15g` for these magnitudes).
pub fn format_angle(v: f64) -> String {
    if v == 0.0 {
        return "0".to_owned();
    }
    let digits = 15 - 1 - v.abs().log10().floor() as i32;
    let mut s = format!("{:.*}", digits.max(0) as usize, v);
    if s.contains('.') {
        s = s.trim_end_matches('0').trim_end_matches('.').to_owned();
    }
    s
}

/// File ▸ New's document types that make an FLA (New Document ▸ General).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DocKind {
    #[default]
    ActionScript3,
    ActionScript2,
    Air,
    AirAndroid,
    AirIos,
    SwfLite4,
}

impl DocKind {
    /// The stage size legacy 5.5 offers for the type.
    pub fn default_size(self) -> (f64, f64) {
        match self {
            Self::AirAndroid => (480.0, 800.0),
            Self::AirIos => (320.0, 480.0),
            Self::SwfLite4 => (240.0, 320.0),
            _ => (550.0, 400.0),
        }
    }
}

/// Ruler units (New Document, Document Settings) and their `rulerUnitType` values, pixels
/// (the default) not written.
pub const RULER_UNITS: [(&str, Option<&str>); 6] = [
    ("Inches", Some("inches")),
    ("Inches (decimal)", Some("decimal inches")),
    ("Points", Some("points")),
    ("Centimeters", Some("centimeters")),
    ("Millimeters", Some("millimeters")),
    ("Pixels", None),
];

/// What New Document ▸ General makes.
#[derive(Debug, Clone, PartialEq)]
pub struct NewDocument {
    pub kind: DocKind,
    pub width: f64,
    pub height: f64,
    /// Index into `RULER_UNITS`.
    pub ruler_units: usize,
    /// Auto-Save's interval (10 minutes by default).
    pub auto_save_minutes: u32,
    pub frame_rate: f64,
    /// `#RRGGBB`.
    pub background_color: String,
    pub auto_save: bool,
}

impl NewDocument {
    /// The dialog's settings for `kind` (legacy 5.5 starts from these each time).
    pub fn of(kind: DocKind) -> Self {
        let (width, height) = kind.default_size();
        Self {
            kind,
            width,
            height,
            ruler_units: RULER_UNITS.len() - 1,
            frame_rate: 24.0,
            background_color: "#FFFFFF".into(),
            auto_save: false,
            auto_save_minutes: 10,
        }
    }
}

impl Default for NewDocument {
    fn default() -> Self {
        Self::of(DocKind::ActionScript3)
    }
}

/// A symbol file (`LIBRARY/<href>`).
#[derive(Debug, Clone, PartialEq)]
pub struct SymbolFile {
    pub item: SymbolItem,
    pub style: XmlStyle,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Xfl(#[from] ide_xfl::Error),
    #[error("{file}: {msg}")]
    Xml { file: String, msg: String },
    #[error("DOMDocument.xml: root is <{0}>, not <DOMDocument>")]
    NotDocument(String),
}

/// A timeline of a document: a scene (by index) or a symbol (by library name).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum TimelineRef {
    Scene(usize),
    Symbol(String),
}

/// An XFL-format document (legacy 5 and later).
#[derive(Debug, Clone, Default)]
pub struct Document {
    pub dom: DomDocument,
    pub dom_style: XmlStyle,
    /// Symbol files by path inside the package (`LIBRARY/Symbol 1.xml`).
    /// Shared by the document's copies until changed.
    pub symbols: BTreeMap<String, Shared<SymbolFile>>,
    /// `PublishSettings.xml`, kept as a generic tree in M1.
    pub publish_settings: Option<XmlDoc>,
    /// Every other file (bitmaps, sounds, `META-INF/`, `mimetype`, the `.xfl` marker, …),
    /// kept byte for byte, plus the package's file order.
    pub other: XflFiles,
}

fn parse(x: &XflFiles, path: &str) -> Result<XmlDoc, Error> {
    let bytes = x
        .get(path)
        .ok_or_else(|| ide_xfl::Error::Missing(path.to_owned()))?;
    xml::parse_document(bytes).map_err(|msg| Error::Xml {
        file: path.to_owned(),
        msg,
    })
}

impl Document {
    /// Compiled clip item `name`'s box (its `movieRect…`, pixels: left, top, right, bottom): the
    /// size of its instances (an AS2 v2 component), as legacy 5.5 measures them.
    pub fn compiled_clip_rect(&self, name: &str) -> Option<(f64, f64, f64, f64)> {
        let item = self
            .dom
            .media
            .iter()
            .flat_map(|l| l.iter())
            .find(|m| m.kind == "DOMCompiledClipItem" && m.name.as_deref() == Some(name))?;
        let a = |k: &str| {
            item.extra
                .attrs
                .iter()
                .find(|(n, _)| n == k)
                .and_then(|(_, v)| v.parse::<f64>().ok())
                .unwrap_or(0.0)
                / 20.0
        };
        Some((
            a("movieRectLeft"),
            a("movieRectTop"),
            a("movieRectRight"),
            a("movieRectBottom"),
        ))
    }

    pub fn load(x: &XflFiles) -> Result<Self, Error> {
        let dom_doc = parse(x, "DOMDocument.xml").map_err(|e| {
            // Why the file doesn't have it.
            let why = |w: &&String| w.starts_with("DOMDocument.xml: ");
            match x.warnings.iter().find(why) {
                Some(w) => Error::Xfl(ide_xfl::Error::Zip(w.clone())),
                None => e,
            }
        })?;
        if dom_doc.root.name != "DOMDocument" {
            return Err(Error::NotDocument(dom_doc.root.name));
        }
        let mut dom = DomDocument::from_xml(&dom_doc.root);
        let mut symbols = BTreeMap::new();
        let mut other = x.clone();
        other.files.remove("DOMDocument.xml");
        for path in x.library_paths() {
            // A damaged symbol doesn't keep the rest from opening; its file stays as it is.
            let d = match parse(x, path) {
                Ok(d) => d,
                Err(e) => {
                    other.damaged = true;
                    other.warnings.push(e.to_string());
                    continue;
                }
            };
            if d.root.name != "DOMSymbolItem" && d.root.name != "DOMComponentItem" {
                continue; // not a symbol: keep the bytes
            }
            symbols.insert(
                path.to_owned(),
                Shared::new(SymbolFile {
                    item: SymbolItem::from_xml(&d.root),
                    style: d.style,
                }),
            );
            other.files.remove(path);
        }
        // Many walks go from a layer to its folder, mask or guide until there is none.
        let scenes = dom.timelines.iter_mut().flat_map(|l| l.iter_mut());
        let nested = symbols
            .values_mut()
            .flat_map(|s| s.item.timeline.iter_mut().flat_map(|l| l.iter_mut()));
        for tl in scenes.chain(nested) {
            for name in mend_layer_parents(tl) {
                let of = tl.name.as_deref().unwrap_or_default();
                other
                    .warnings
                    .push(format!("the folder or mask of layer \"{name}\" of {of}"));
            }
        }
        let publish_settings = match x.get("PublishSettings.xml") {
            Some(b) if !b.is_empty() => match parse(x, "PublishSettings.xml") {
                Ok(d) => {
                    other.files.remove("PublishSettings.xml");
                    Some(d)
                }
                Err(e) => {
                    other.damaged = true;
                    other.warnings.push(e.to_string());
                    None
                }
            },
            _ => None,
        };
        Ok(Self {
            dom,
            dom_style: dom_doc.style,
            symbols,
            publish_settings,
            other,
        })
    }

    /// Writes the document back to package files.
    pub fn save(&self) -> XflFiles {
        let mut out = self.other.clone();
        let mut root = self.dom.to_xml();
        armature_styles(&mut root);
        // Edge strings laid out as legacy 5.5 (version 11) saves them; later versions' files keep
        // their own layout.
        let wrap = self.dom.major_version.is_none_or(|v| v <= 11);
        let dom = XmlDoc {
            root,
            style: XmlStyle {
                wrap_edges: wrap,
                ..self.dom_style.clone()
            },
        };
        out.files
            .insert("DOMDocument.xml".into(), dom.to_bytes().into());
        for (path, s) in &self.symbols {
            let mut root = s.item.to_xml();
            armature_styles(&mut root);
            let d = XmlDoc {
                root,
                style: XmlStyle {
                    wrap_edges: wrap,
                    ..s.style.clone()
                },
            };
            out.files.insert(path.clone(), d.to_bytes().into());
        }
        if let Some(p) = &self.publish_settings {
            out.files
                .insert("PublishSettings.xml".into(), p.to_bytes().into());
        }
        out
    }

    /// A new, empty document (File ▸ New): 550 × 400 at 24 fps on white, one scene with one
    /// empty layer. `name` names the package's `.xfl` marker file.
    pub fn new_blank(name: &str) -> Self {
        Self::new_document(name, &NewDocument::default())
    }

    /// A new document as New Document ▸ General makes it: each type's Publish Settings and stage,
    /// and the dialog's settings.
    pub fn new_document(name: &str, n: &NewDocument) -> Self {
        // Legacy 5.5's Publish Settings for a new document (SWF Player 10.2, ActionScript 3.0, SWF
        // and HTML), its file names from the document's.
        const PUBLISH_SETTINGS: &str = include_str!("new-PublishSettings.xml");
        const DOM: &str = concat!(
            r#"<DOMDocument xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" "#,
            r#"xmlns="http://ns.adobe.com/xfl/2008/" currentTimeline="1" xflVersion="2.1" "#,
            r#"creatorInfo="SplashCraft">"#,
            "\n     <timelines>",
            "\n          <DOMTimeline name=\"Scene 1\">",
            "\n               <layers>",
            "\n                    <DOMLayer name=\"Layer 1\" color=\"#4FFF4F\" current=\"true\" isSelected=\"true\">",
            "\n                         <frames>",
            "\n                              <DOMFrame index=\"0\" keyMode=\"9728\">",
            "\n                                   <elements/>",
            "\n                              </DOMFrame>",
            "\n                         </frames>",
            "\n                    </DOMLayer>",
            "\n               </layers>",
            "\n          </DOMTimeline>",
            "\n     </timelines>",
        );
        // AIR for iOS marks its output type (an .ipa).
        let dom = if n.kind == DocKind::AirIos {
            format!(
                "{DOM}\n     <persistentData>\
                 \n          <PD n=\"com.adobe.flash.anemoi.output.type\" v=\"ipa\"/>\
                 \n     </persistentData>\n</DOMDocument>"
            )
        } else {
            format!("{DOM}\n</DOMDocument>")
        };
        let stem = name.strip_suffix(".fla").unwrap_or(name);
        let mut ps = PUBLISH_SETTINGS
            .replace("{stem}", stem)
            .replace(
                "<Width>550</Width>",
                &format!("<Width>{}</Width>", crate::xmlmap::format_number(n.width)),
            )
            .replace(
                "<Height>400</Height>",
                &format!(
                    "<Height>{}</Height>",
                    crate::xmlmap::format_number(n.height)
                ),
            );
        let mut set = |tag: &str, from: &str, to: &str| {
            let (a, b) = (
                format!("<{tag}>{from}</{tag}>"),
                format!("<{tag}>{to}</{tag}>"),
            );
            debug_assert!(ps.contains(&a), "{a}");
            ps = ps.replacen(&a, &b, 1);
        };
        match n.kind {
            DocKind::ActionScript3 => {}
            DocKind::ActionScript2 => set("ActionScriptVersion", "3", "2"),
            DocKind::Air => {
                set("html", "1", "0");
                set("ExternalPlayer", "FlashPlayer10.2", "AdobeAIR2_6");
            }
            DocKind::AirAndroid => set("ExternalPlayer", "FlashPlayer10.2", "android_0"),
            DocKind::AirIos => {
                set("html", "1", "0");
                set("ExternalPlayer", "FlashPlayer10.2", "PFI1_0");
            }
            DocKind::SwfLite4 => {
                set("Version", "11", "10");
                set("ExternalPlayer", "FlashPlayer10.2", "FlashLite40");
                set("DeviceSound", "0", "1");
                set("IncludeXMP", "1", "0");
            }
        }
        let files = [
            ("mimetype".to_owned(), b"application/vnd.adobe.xfl".to_vec()),
            (format!("{stem}.xfl"), b"PROXY-CS5".to_vec()),
            ("DOMDocument.xml".to_owned(), dom.into_bytes()),
            ("PublishSettings.xml".to_owned(), ps.into_bytes()),
            ("MobileSettings.xml".to_owned(), Vec::new()),
        ];
        let mut x = XflFiles::from_files(files);
        x.order = vec![
            "mimetype".into(),
            format!("{stem}.xfl"),
            "LIBRARY/".into(),
            "META-INF/".into(),
            "DOMDocument.xml".into(),
            "PublishSettings.xml".into(),
            "MobileSettings.xml".into(),
        ];
        let mut doc = Self::load(&x).expect("the blank document template loads");
        let d = &mut doc.dom;
        d.set_width_keeping_projection(n.width);
        d.height = (n.height != 400.0).then_some(n.height);
        d.frame_rate = (n.frame_rate != 24.0).then_some(n.frame_rate);
        d.background_color = (!n.background_color.eq_ignore_ascii_case("#FFFFFF"))
            .then(|| n.background_color.to_ascii_uppercase());
        d.ruler_unit_type = RULER_UNITS
            .get(n.ruler_units)
            .and_then(|u| u.1)
            .map(str::to_owned);
        d.auto_save_enabled = n.auto_save.then_some(true);
        d.auto_save_interval_minutes = (n.auto_save_minutes != 10).then_some(n.auto_save_minutes);
        doc
    }

    /// The scenes, in order.
    pub fn scenes(&self) -> impl Iterator<Item = &Timeline> {
        self.dom.timelines.iter().flat_map(List::iter)
    }

    /// The timeline `t` names.
    pub fn timeline(&self, t: &TimelineRef) -> Option<&Timeline> {
        match t {
            TimelineRef::Scene(i) => self.scenes().nth(*i),
            TimelineRef::Symbol(name) => self
                .symbols
                .values()
                .find(|s| s.item.name.as_deref() == Some(name))
                .and_then(|s| s.item.timeline()),
        }
    }

    /// The timeline `t` names, for editing.
    pub fn timeline_mut(&mut self, t: &TimelineRef) -> Option<&mut Timeline> {
        match t {
            TimelineRef::Scene(i) => self.dom.timelines.as_mut()?.iter_mut().nth(*i),
            TimelineRef::Symbol(name) => self
                .symbols
                .values_mut()
                .find(|s| s.item.name.as_deref() == Some(name))?
                .item
                .timeline
                .as_mut()?
                .iter_mut()
                .next(),
        }
    }

    /// The symbol stored at `LIBRARY/<href>`.
    pub fn symbol(&self, href: &str) -> Option<&SymbolItem> {
        self.symbols
            .get(&format!("LIBRARY/{href}"))
            .map(|s| &s.item)
    }
}

/// Armatures drawn with Style None are saved as Line, as legacy 5.5 saves them: None lasts only
/// while the document is open.
fn armature_styles(e: &mut Element) {
    if e.name == "IKTree"
        && let Some(a) = e
            .attrs
            .iter_mut()
            .find(|(k, v)| k == "displayStyle" && v == "none")
    {
        a.1 = "line".to_owned();
    }
    for c in &mut e.children {
        if let xml::Node::Element(c) = c {
            armature_styles(c);
        }
    }
}

/// Takes away the parents of a damaged file's layers that name no layer, or go round in a ring.
/// The names of the layers that lost theirs.
fn mend_layer_parents(tl: &mut Timeline) -> Vec<String> {
    let Some(layers) = &mut tl.layers else {
        return Vec::new();
    };
    let mut up: Vec<Option<usize>> = (layers.iter())
        .map(|l| l.parent_layer_index.map(|p| p as usize))
        .collect();
    let n = up.len();
    let mut lost = Vec::new();
    for (i, l) in layers.iter_mut().enumerate() {
        let Some(first) = up[i] else { continue };
        let mut at = Some(first);
        let mut steps = 0;
        while let Some(p) = at.filter(|&p| p != i && p < n && steps <= n) {
            at = up[p];
            steps += 1;
        }
        // Back at this layer, or it names none; a ring further up is mended at its own layers.
        if at == Some(i) || first >= n {
            up[i] = None;
            l.parent_layer_index = None;
            lost.push(l.name.clone().unwrap_or_default());
        }
    }
    lost
}

#[cfg(test)]
mod blank_tests {
    use super::*;

    #[test]
    fn blank_document_round_trips() {
        let d = Document::new_blank("Untitled-1.fla");
        assert_eq!(d.dom.width(), 550.0);
        assert_eq!(d.scenes().count(), 1);
        let x = d.save();
        assert!(x.get("Untitled-1.xfl").is_some());
        let again = Document::load(&x).unwrap();
        assert_eq!(again.save().files, x.files);
    }

    #[test]
    fn width_round_trip_drops_the_angle() {
        let mut d = Document::new_blank("Untitled-1.fla");
        for w in [600.0, 728.0, 240.0, 550.05] {
            d.dom.set_width_keeping_projection(w);
            assert!(d.dom.view_angle_3d.is_some());
            d.dom.set_width_keeping_projection(550.0);
            assert_eq!(d.dom.view_angle_3d, None, "{w}");
            assert_eq!(d.dom.width, None);
        }
        assert_eq!(format_angle(55.0853013792), "55.0853013792");
        assert_eq!(format_angle(25.595870795781123), "25.5958707957811");
    }
}
