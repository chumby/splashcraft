//! [`TimelineClass`] → the `make_movieclip` plug legacy 5.5 IDE hands its compiler
//! ([`crate::batch::movieclip::TimelinePlug`]), and diagnostics back to the IDE's frame scripts.
//!
//! What the IDE puts into the plug was reconstructed from its output and reproduced byte for
//! byte: one include `frame<N>`
//! (hoisting) per frame with scripts, holding each layer's script top layer first, each followed
//! by `"\n"`; then one include named like the class (no hoisting) with
//! `addFrameScript(0, frame1, 1, frame2);\n`; an empty main script whose file name is the FLA's
//! folder; and one `import <name>;\n` per applicable `implicitImports.xml` entry.

use as3c_syntax::input::InputBuffer;

use crate::batch::SourceFile;
use crate::batch::movieclip::{TimelineInclude, TimelinePlug};
use crate::{Target, TimelineClass, UnitId};

/// An `implicitImports.xml` entry: name, `swfVersion`, `airVersion`, `flashLiteVersion`.
type ImplicitImport = (&'static str, Option<&'static str>, Option<&'static str>, Option<&'static str>);

/// Legacy 5.5 `implicitImports.xml`.
const IMPLICIT_IMPORTS: &[ImplicitImport] = &[
    ("adobe.utils.*", None, None, None),
    ("flash.accessibility.*", None, None, None),
    ("flash.data.*", Some("0"), Some("1.0"), None),
    ("flash.desktop.*", Some("10"), Some("1.0"), None),
    ("flash.display.*", None, None, None),
    ("flash.errors.*", None, None, None),
    ("flash.events.*", None, None, None),
    ("flash.external.*", None, None, None),
    ("flash.filesystem.*", Some("0"), Some("1.0"), None),
    ("flash.filters.*", None, None, None),
    ("flash.geom.*", None, None, None),
    ("flash.globalization.*", Some("10"), Some("1.0"), Some("0")),
    ("flash.html.*", Some("0"), Some("1.0"), None),
    ("flash.media.*", None, None, None),
    ("flash.net.*", None, None, None),
    ("flash.net.dns.*", Some("0"), Some("2.0"), None),
    ("flash.net.drm.*", Some("10"), Some("1.5"), Some("0")),
    ("flash.printing.*", None, None, None),
    ("flash.profiler.*", None, None, None),
    ("flash.sampler.*", None, Some("0"), None),
    ("flash.security.*", Some("0"), Some("1.0"), None),
    ("flash.sensors.*", Some("10"), Some("2.0"), None),
    ("flash.system.*", None, None, None),
    ("flash.text.*", None, None, None),
    ("flash.text.ime.*", Some("10"), Some("1.5"), None),
    ("flash.text.engine.*", Some("10"), Some("0"), None),
    ("flash.ui.*", None, None, None),
    ("flash.utils.*", None, None, None),
    ("flash.xml.*", None, None, None),
];

/// `version` (a minimum, "0" = never) admits `have`.
fn admits(version: Option<&str>, have: f64) -> bool {
    match version.map(|v| v.parse::<f64>().unwrap_or(0.0)) {
        None => true,
        Some(v) => v != 0.0 && have >= v,
    }
}

/// The implicit-import script legacy 5.5 compiles timeline code with: `import <name>;\n` for each
/// `implicitImports.xml` entry the target admits, in file order (24 lines for FP10). Checked on
/// legacy 5.5 publishes for every target: `swfVersion` against 9 or 10,
/// `flashLiteVersion` for SWF Lite 4; AIR documents use the player rules (`airVersion` is not used,
/// so `flash.filesystem` is not imported and `flash.sampler` is).
pub fn implicit_import_script(target: Target) -> String {
    let mut out = String::new();
    for &(name, swf, _air, lite) in IMPLICIT_IMPORTS {
        let ok = match target {
            Target::SwfLite4 if lite.is_some() => admits(lite, 4.0),
            Target::Fp9 => admits(swf, 9.0),
            _ => admits(swf, 10.0),
        };
        if ok {
            out.push_str("import ");
            out.push_str(name);
            out.push_str(";\n");
        }
    }
    out
}

/// One frame include: its name and the 1-based line each frame script starts on.
struct FrameInclude {
    name: String,
    starts: Vec<(u32, UnitId)>,
}

/// How to map a timeline plug's diagnostics back to the IDE.
pub(crate) struct TimelineMap {
    frames: Vec<FrameInclude>,
    /// Diagnostics in generated code go here (with their line in the generated code).
    unit_id: UnitId,
    /// `class_provided`: the class file's path (its diagnostics keep their place).
    source_path: Option<String>,
}

impl TimelineMap {
    /// The IDE unit and the line within it for a diagnostic of this timeline's plug.
    pub(crate) fn map(&self, origin: &str, line: i32, col: i32) -> (UnitId, u32, u32) {
        if self.source_path.as_deref() == Some(origin) {
            return (origin.to_string(), line.max(0) as u32, col.max(0) as u32);
        }
        if let Some(f) = self.frames.iter().find(|f| f.name == origin)
            && line > 0
            && let Some((start, unit)) = f.starts.iter().rev().find(|(s, _)| *s as i32 <= line)
        {
            return (unit.clone(), (line as u32) - start + 1, col.max(0) as u32);
        }
        // A file a script includes, or a generated class's base class (the main script's origin
        // is a folder).
        if origin.contains('/') && !origin.ends_with('/') {
            return (origin.to_string(), line.max(0) as u32, col.max(0) as u32);
        }
        // Generated code: legacy 5.5 reports it against the class with the line in the generated
        // include (`Spr, Line 1 1180: ...`).
        (self.unit_id.clone(), line.max(0) as u32, col.max(0) as u32)
    }
}

/// The plug for a timeline class. `source` is the class file for `class_provided`; `folder` is the
/// main script's file name for a generated class (legacy 5.5: the FLA's folder with a trailing
/// `/`).
pub(crate) fn timeline_plug(
    t: &TimelineClass,
    folder: &str,
    declare_stage_instances: bool,
    source: Option<SourceFile>,
) -> (TimelinePlug, TimelineMap) {
    let mut frames: Vec<u32> = t.frame_scripts.iter().map(|s| s.frame_index).collect();
    frames.sort_unstable();
    frames.dedup();
    let mut includes = Vec::new();
    let mut maps = Vec::new();
    for &f in &frames {
        let mut text = String::new();
        let mut starts = Vec::new();
        for s in t.frame_scripts.iter().filter(|s| s.frame_index == f) {
            let pos = text.encode_utf16().count();
            text.push_str(&s.source);
            text.push('\n');
            starts.push((pos, s.unit_id.clone()));
        }
        // Lines as ASC counts them in the include.
        let mut buf = InputBuffer::from_text(&text);
        let starts = starts.into_iter().map(|(pos, u)| (buf.line(pos as i32), u)).collect();
        let name = format!("frame{}", f + 1);
        includes.push(TimelineInclude { name: name.clone(), text: text.into_bytes(), hoisting: true });
        maps.push(FrameInclude { name, starts });
    }
    let short = t.qualified_name.rsplit('.').next().unwrap_or(&t.qualified_name).to_string();
    // The constructor: `addFrameScript`, then each runtime armature's set-up method.
    let mut ctor = String::new();
    if !frames.is_empty() {
        let args: Vec<String> = frames.iter().map(|f| format!("{f}, frame{}", f + 1)).collect();
        ctor.push_str(&format!("addFrameScript({});\n", args.join(", ")));
    }
    for c in &t.component_setups {
        ctor.push_str(&format!("{}();\n", c.name));
    }
    for s in &t.string_setups {
        ctor.push_str(&format!("{}();\n", s.name));
    }
    // Accessibility: the instances', the document's on `root`, then the tab indexes.
    let acc = &t.accessibility;
    for a in &acc.instances {
        ctor.push_str(&format!("{}();\n", a.name));
    }
    if !acc.root.is_empty() {
        ctor.push_str("this.root.accessibilityProperties = new flash.accessibility.AccessibilityProperties();\n");
        for (k, v) in &acc.root {
            ctor.push_str(&format!("this.root.accessibilityProperties.{k} = {v};\n"));
        }
    }
    for (name, _, _) in &acc.tabs {
        ctor.push_str(&format!("{name}();\n"));
    }
    if !t.locale_setup.is_empty() {
        ctor.push_str("import fl.lang.Locale;\n");
    }
    let on_frames = t.ik_setups.iter().any(|ik| ik.frames.is_some());
    if on_frames {
        // `fl.ik` is imported here, in the constructor, not in the class body: the methods'
        // namespace sets (`__setIKDict[…]`) lack it, while its package name is known when they are
        // parsed after the includes.
        ctor.insert_str(0, "import fl.ik.*;\n");
        ctor.push_str("addEventListener(Event.FRAME_CONSTRUCTED, __setIK_handler, false, 0, true);\n");
    } else {
        for ik in &t.ik_setups {
            ctor.push_str(&format!("{}();\n", ik.name));
        }
    }
    ctor.push_str(&t.constructor_setup);
    ctor.push_str(&t.locale_setup);
    // Hoisting on: its own statements go into the constructor as they are, but an include after it
    // (the RSL preloader's) is walked with its flag, its definitions hoisted into the class.
    // In a document class the preloader's code stays in the constructor, its variable and functions
    // local: the include comes first.
    if t.class_provided && !t.rsl_setup.is_empty() {
        includes.push(TimelineInclude { name: short.clone(), text: t.rsl_setup.clone().into_bytes(), hoisting: false });
    }
    if !ctor.is_empty() {
        includes.push(TimelineInclude { name: short.clone(), text: ctor.into_bytes(), hoisting: true });
    }
    // The RSL preloader: an include of its own after the constructor's, so MovieClipMaker puts its
    // statements before the constructor's return and its definitions in the class
    // (`__rslPreloader`, `__initRSLPreloader`, `__handleRSLEvent`).
    if !t.class_provided && !t.rsl_setup.is_empty() {
        includes.push(TimelineInclude { name: short, text: t.rsl_setup.clone().into_bytes(), hoisting: false });
    }
    // The set-up methods go into the class body (`initScriptString`).
    let mut components: String = t
        .component_setups
        .iter()
        .map(|c| {
            let i = &c.instance;
            let mut m =
                format!("function {}() {{\n\ttry {{\n\t\t{i}[\"componentInspectorSetting\"] = true;\n\t}} catch (e:Error) {{\n\t}}\n", c.name);
            for (k, v) in &c.properties {
                let Some((_, coll)) = c.collections.iter().find(|(p, _)| p == k) else {
                    m.push_str(&format!("\t{i}.{k} = {v};\n"));
                    continue;
                };
                // A collection, as legacy 5.5 builds one.
                let items: Vec<String> = coll
                    .items
                    .iter()
                    .map(|it| format!("{{{}}}", it.iter().map(|(f, v)| format!("{f}:{v}")).collect::<Vec<_>>().join(", ")))
                    .collect();
                let (cls, item) = (&coll.class, &coll.item_class);
                m.push_str(&format!(
                    "\tvar collObj:{cls} = new {cls}();\n\tvar collItem:{item};\n\tvar collProps:Array;\n\tvar collProp:Object;\n\tvar i:int;\n\tvar j:*;\n\tcollProps = [{}];\n\tfor (i = 0; i < collProps.length; i++) {{\n\t\tcollItem = new {item}();\n\t\tcollProp = collProps[i];\n\t\tfor (j in collProp) {{\n\t\t\tcollItem[j] = collProp[j];\n\t\t}}\n\t\tcollObj.addItem(collItem);\n\t}}\n\t{i}.{k} = collObj;\n",
                    items.join(", ")
                ));
            }
            m.push_str(&format!("\ttry {{\n\t\t{i}[\"componentInspectorSetting\"] = false;\n\t}} catch (e:Error) {{\n\t}}\n}}\n"));
            m
        })
        .collect();
    // The collections' classes (`fl.data.DataProvider`, `fl.data.SimpleCollectionItem`).
    let mut imports: Vec<&String> = Vec::new();
    for (_, coll) in t.component_setups.iter().flat_map(|c| &c.collections) {
        for c in [&coll.class, &coll.item_class] {
            if !imports.contains(&c) {
                imports.push(c);
            }
        }
    }
    if !imports.is_empty() {
        components = imports.iter().map(|c| format!("import {c};\n")).collect::<String>() + &components;
    }
    for a in &acc.instances {
        let i = &a.instance;
        components
            .push_str(&format!("function {}() {{\n\t{i}.accessibilityProperties = new flash.accessibility.AccessibilityProperties();\n", a.name));
        for (k, v) in &a.properties {
            components.push_str(&format!("\t{i}.accessibilityProperties.{k} = {v};\n"));
        }
        components.push_str("}\n");
    }
    for (name, i, n) in &acc.tabs {
        components.push_str(&format!("function {name}() {{\n\t{i}.tabIndex = {n};\n}}\n"));
    }
    if !t.string_setups.is_empty() {
        components.push_str("import fl.lang.Locale;\n");
    }
    for s in &t.string_setups {
        let (i, id) = (&s.instance, as3_string(&s.id));
        components.push_str(&format!(
            "function {}() {{\n\tif ({i} == null) {{\n\t\tfl.lang.Locale.addDelayedInstance({{parent: this, instanceName: {}}}, {id});\n\t}} else if (fl.lang.Locale.checkXMLStatus()) {{\n\t\t{i}.text = fl.lang.Locale.loadString({id});\n\t}} else {{\n\t\tfl.lang.Locale.addDelayedInstance({i}, {id});\n\t}}\n}}\n",
            s.name,
            as3_string(i)
        ));
    }
    let init_script = (!t.ik_setups.is_empty()).then(|| {
        // With the frame handler, `fl.ik` is imported in the constructor (above); `flash.*` is
        // open already.
        let mut s = String::from(if on_frames { "" } else { "import fl.ik.*;\n" });
        if !on_frames {
            for ik in &t.ik_setups {
                s.push_str(&format!(
                    "function {}() {{\n\tfl.ik.IKManager.trackIKArmature(fl.ik.IKManager.loadXMLFromStringForArmature({}, this));\n}}\n",
                    ik.name,
                    as3_string(&ik.xml)
                ));
            }
            return s;
        }
        s.push_str("var __setIKDict:Dictionary = new Dictionary(true);\nvar __lastFrameIK:int = -1;\n");
        for ik in &t.ik_setups {
            let (a, b) = ik.frames.unwrap_or((1, 1));
            let r = &ik.root_instance;
            s.push_str(&format!(
                "function {}(f:int) {{\n\tif ({r} != null && f >= {a} && f <= {b} && (__setIKDict[{r}] == undefined || !(int(__setIKDict[{r}]) >= {a} && int(__setIKDict[{r}]) <= {b}))) {{\n\t\t__setIKDict[{r}] = f;\n\t\tfl.ik.IKManager.trackIKArmature(fl.ik.IKManager.loadXMLFromStringForArmature({}, this));\n\t}}\n}}\n",
                ik.name,
                as3_string(&ik.xml)
            ));
        }
        s.push_str("function __setIK_handler(e:Object) {\n\tvar f:int = currentFrame;\n\tif (__lastFrameIK == f) return;\n\t__lastFrameIK = f;\n");
        for ik in &t.ik_setups {
            s.push_str(&format!("\t{}(f);\n", ik.name));
        }
        s.push_str("}\n");
        s
    });
    // Generated classes get the stage instances even with "Automatically declare stage
    // instances" off; a class of the user's only with it on.
    let instances = if t.class_provided && !declare_stage_instances {
        Vec::new()
    } else {
        t.stage_instances.iter().map(|i| (i.name.clone(), i.type_qname.clone())).collect()
    };
    let (filename, script, source_path) = match source {
        Some(f) => (f.path.clone(), f.text, Some(f.path)),
        None => (folder.to_string(), Vec::new(), None),
    };
    let plug = TimelinePlug {
        classname: t.qualified_name.clone(),
        base_classname: t.base_class.clone(),
        class_provided: t.class_provided,
        filename,
        script,
        includes,
        instances,
        init_script: match (components.is_empty(), init_script) {
            (true, i) => i,
            (false, None) => Some(components),
            (false, Some(i)) => Some(components + &i),
        },
    };
    (plug, TimelineMap { frames: maps, unit_id: t.unit_id.clone(), source_path })
}

/// `s` as an AS3 string literal.
fn as3_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FrameScript, StageInstance};

    #[test]
    fn implicit_imports_fp10() {
        let s = implicit_import_script(Target::Fp10);
        assert_eq!(s.lines().count(), 24);
        assert!(s.starts_with("import adobe.utils.*;\nimport flash.accessibility.*;\nimport flash.desktop.*;\n"));
        assert_eq!(implicit_import_script(Target::Fp10_2), s);
        assert!(!implicit_import_script(Target::Fp9).contains("flash.text.engine"));
        assert!(!implicit_import_script(Target::SwfLite4).contains("flash.globalization"));
        assert_eq!(implicit_import_script(Target::Air2_6), s);
    }

    #[test]
    fn joins_layers_and_maps_lines() {
        let fs = |frame_index, unit: &str, source: &str| FrameScript { frame_index, unit_id: unit.into(), source: source.into() };
        let t = TimelineClass {
            qualified_name: "a_fla.MainTimeline".into(),
            base_class: "flash.display.MovieClip".into(),
            class_provided: false,
            unit_id: "main".into(),
            stage_instances: vec![StageInstance { name: "ball".into(), type_qname: "flash.display.MovieClip".into() }],
            frame_scripts: vec![fs(1, "f2", "stop();"), fs(0, "top", "var a = 1;\nvar b = 2;"), fs(0, "bottom", "var c;\r\n\n")],
            ik_setups: Vec::new(),
            component_setups: Vec::new(),
            string_setups: Vec::new(),
            locale_setup: String::new(),
            constructor_setup: String::new(),
            rsl_setup: String::new(),
            accessibility: Default::default(),
        };
        let (p, m) = timeline_plug(&t, "/fla/", true, None);
        assert_eq!(p.filename, "/fla/");
        let names: Vec<&str> = p.includes.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, ["frame1", "frame2", "MainTimeline"]);
        assert_eq!(p.includes[0].text, b"var a = 1;\nvar b = 2;\nvar c;\r\n\n\n");
        assert_eq!(p.includes[2].text, b"addFrameScript(0, frame1, 1, frame2);\n");
        assert_eq!(m.map("frame1", 2, 5), ("top".into(), 2, 5));
        assert_eq!(m.map("frame1", 3, 5), ("bottom".into(), 1, 5));
        assert_eq!(m.map("frame2", 1, 1), ("f2".into(), 1, 1));
        assert_eq!(m.map("MainTimeline", 1, 19), ("main".into(), 1, 19));

        // Two layers on frame 1, as legacy 5.5's IDE joins them.
        let t = TimelineClass {
            frame_scripts: vec![fs(0, "top", "trace(\"top\", low);\nvar high:int = 2;\n"), fs(0, "bottom", "var low:int = 1;\ntrace(\"bottom\");\n")],
            ik_setups: Vec::new(),
            ..t
        };
        let (p, m) = timeline_plug(&t, "/fla/", true, None);
        assert_eq!(p.includes[0].text, b"trace(\"top\", low);\nvar high:int = 2;\n\nvar low:int = 1;\ntrace(\"bottom\");\n\n");
        assert_eq!(m.map("frame1", 4, 5), ("bottom".into(), 1, 5));
    }
}
