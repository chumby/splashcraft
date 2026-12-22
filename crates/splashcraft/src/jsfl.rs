//! The JSFL each History step corresponds to (History ▸ Copy Steps and Save As Command, PLAN §12a),
//! as legacy 5.5's History panel records it. The text runs on SplashCraft's JSFL (`ide_jsfl`) and,
//! for what legacy 5.5 also has, on legacy 5.5.

use crate::session::{FrameAction, FrameSel, LayerAction, LibraryAction};

pub(crate) const DOC: &str = "fl.getDocumentDOM()";
pub const TL: &str = "fl.getDocumentDOM().getTimeline()";

/// A JavaScript string literal.
pub fn q(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || c == '\u{2028}' || c == '\u{2029}' => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A number as JavaScript writes it (whole numbers without a fraction).
pub fn n(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}

/// A Timeline frame command on the selected frames: per layer, that layer selected and the
/// method on the frame range (Cut and Paste through the frame selection).
pub fn frames(a: FrameAction, sel: FrameSel) -> Option<String> {
    let (f0, f1) = sel.frames;
    let single = f1 <= f0 + 1;
    let layers = sel.layers.0..=sel.layers.1;
    let selection = || {
        let list: Vec<String> = layers.clone().map(|l| format!("{l}, {f0}, {f1}")).collect();
        format!("{TL}.setSelectedFrames([{}], true);\n", list.join(", "))
    };
    let call = match a {
        FrameAction::CopyFrames
        | FrameAction::MotionTween
        | FrameAction::CopyMotion
        | FrameAction::PasteMotion
        | FrameAction::PasteMotionSpecial
        | FrameAction::SplitMotion
        | FrameAction::JoinMotions
        | FrameAction::ReverseKeyframes
        | FrameAction::ReversePath
        | FrameAction::Roving(_)
        | FrameAction::FrameByFrame
        | FrameAction::Tween3D
        | FrameAction::InsertKeyOf(_)
        | FrameAction::ClearKeyOf(_)
        | FrameAction::ViewKeys(_)
        | FrameAction::CopyProperties
        | FrameAction::PasteProperties
        | FrameAction::PastePropertiesSpecial
        | FrameAction::SyncSymbols
        | FrameAction::InsertPose
        | FrameAction::ClearPose
        | FrameAction::RemoveArmature
        | FrameAction::CutPose
        | FrameAction::CopyPose
        | FrameAction::PastePose => return None,
        FrameAction::CutFrames => return Some(format!("{}{TL}.cutFrames();", selection())),
        FrameAction::PasteFrames => return Some(format!("{}{TL}.pasteFrames();", selection())),
        FrameAction::InsertFrame => format!("insertFrames({}, false, {f0})", f1 - f0),
        FrameAction::RemoveFrames => format!("removeFrames({f0}, {f1})"),
        FrameAction::InsertKeyframe if single => format!("insertKeyframe({f0})"),
        FrameAction::InsertKeyframe | FrameAction::ConvertToKeyframes => {
            format!("convertToKeyframes({f0}, {f1})")
        }
        FrameAction::InsertBlankKeyframe if single => format!("insertBlankKeyframe({f0})"),
        FrameAction::InsertBlankKeyframe | FrameAction::ConvertToBlankKeyframes => {
            format!("convertToBlankKeyframes({f0}, {f1})")
        }
        FrameAction::ClearKeyframe => format!("clearKeyframes({f0}, {f1})"),
        FrameAction::ClearFrames => format!("clearFrames({f0}, {f1})"),
        FrameAction::Reverse => format!("reverseFrames({f0}, {f1})"),
        FrameAction::ClassicTween => format!("createMotionTween({f0}, {f1})"),
        FrameAction::ShapeTween => {
            format!("setFrameProperty(\"tweenType\", \"shape\", {f0}, {f1})")
        }
        FrameAction::RemoveTween => {
            format!("setFrameProperty(\"tweenType\", \"none\", {f0}, {f1})")
        }
    };
    Some(
        layers
            .map(|l| format!("{TL}.setSelectedLayers({l});\n{TL}.{call};"))
            .collect::<Vec<_>>()
            .join("\n"),
    )
}

/// A layer command on layer `cur` (the current one).
pub fn layer(a: &LayerAction, cur: usize) -> Option<String> {
    use ide_command::layers::{Kind, Prop};
    Some(match a {
        LayerAction::New(k) => {
            let t = match k {
                Kind::Normal => "normal",
                Kind::Guide => "guide",
                Kind::Folder => "folder",
                Kind::Mask => "mask",
            };
            format!(
                "{TL}.setSelectedLayers({cur});\n{TL}.addNewLayer(\"\", {}, true);",
                q(t)
            )
        }
        LayerAction::Delete => format!("{TL}.deleteLayer({cur});"),
        LayerAction::Duplicate => format!("{TL}.duplicateLayers({cur});"),
        LayerAction::Cut => format!("{TL}.cutLayers({cur});"),
        LayerAction::Copy => return None,
        LayerAction::Paste => format!("{TL}.pasteLayers({cur});"),
        LayerAction::Move { to, above, .. } => format!("{TL}.reorderLayer({cur}, {to}, {above});"),
        LayerAction::Props(i, props) => {
            let mut s = String::new();
            for p in props {
                if let Some(j) = layer(&LayerAction::Set(*i, p.clone()), cur) {
                    s.push_str(&j);
                    s.push('\n');
                }
            }
            s.trim_end().to_owned()
        }
        LayerAction::MotionGuide => {
            format!("{TL}.setSelectedLayers({cur});\n{TL}.addMotionGuide();")
        }
        // Recorded by Session::layer_action (it depends on the layers' flags).
        LayerAction::Solo(..) => return None,
        LayerAction::Column(which, p) => {
            let (name, v) = match p {
                Prop::Visible(b) => ("visible", b.to_string()),
                Prop::Locked(b) => ("locked", b.to_string()),
                Prop::Outline(b) => ("outline", b.to_string()),
                _ => return None,
            };
            which
                .iter()
                .map(|i| format!("{TL}.layers[{i}].{name} = {v};"))
                .collect::<Vec<_>>()
                .join("\n")
        }
        LayerAction::ShowAll => format!(
            "{TL}.setLayerProperty('visible', true, 'all');\n\
             {TL}.setLayerProperty('locked', false, 'all');"
        ),
        LayerAction::SetMany(which, Prop::Open(b)) => {
            let mut s = String::new();
            for i in which {
                s.push_str(&format!("{TL}.expandFolder({b}, false, {i});\n"));
            }
            s.trim_end().to_owned()
        }
        LayerAction::SetMany(which, p) => {
            let (name, v) = match p {
                Prop::Visible(b) => ("visible", b.to_string()),
                Prop::Locked(b) => ("locked", b.to_string()),
                _ => return None,
            };
            // Not setLayerProperty with "selected", which is the current layer only.
            which
                .iter()
                .map(|i| format!("{TL}.layers[{i}].{name} = {v};"))
                .collect::<Vec<_>>()
                .join("\n")
        }
        LayerAction::Set(i, Prop::Open(b)) => format!("{TL}.expandFolder({b}, false, {i});"),
        LayerAction::IntoFolder(f) => {
            format!("{TL}.layers[{cur}].parentLayer = {TL}.layers[{f}];")
        }
        LayerAction::Set(i, p) => {
            let (name, v) = match p {
                Prop::Name(s) => ("name", q(s)),
                Prop::Visible(b) => ("visible", b.to_string()),
                Prop::Locked(b) => ("locked", b.to_string()),
                Prop::Outline(b) => ("outline", b.to_string()),
                Prop::Color(c) => ("color", q(c)),
                Prop::Type(t) => ("layerType", q(t)),
                Prop::Height(h) => ("height", h.to_string()),
                Prop::Open(_) => unreachable!("expandFolder above"),
            };
            format!(
                "{TL}.setSelectedLayers({i});\n{TL}.setLayerProperty({}, {v}, \"selected\");",
                q(name)
            )
        }
    })
}

/// A Library panel command.
pub fn library(a: &LibraryAction) -> Option<String> {
    let lib = format!("{DOC}.library");
    Some(match a {
        LibraryAction::Duplicate(n) => {
            format!(
                "{lib}.selectItem({});\n{lib}.duplicateItem({});",
                q(n),
                q(n)
            )
        }
        LibraryAction::Rename(n, new) => {
            format!("{lib}.selectItem({});\n{lib}.renameItem({});", q(n), q(new))
        }
        LibraryAction::Delete(n) => format!("{lib}.deleteItem({});", q(n)),
        LibraryAction::DeleteAll(names) => {
            let mut s = String::new();
            for (i, n) in names.iter().enumerate() {
                // `false`: besides those selected.
                let add = if i == 0 { "" } else { ", false" };
                s.push_str(&format!("{lib}.selectItem({}{add});\n", q(n)));
            }
            s.push_str(&format!("{lib}.deleteItem();"));
            s
        }
        LibraryAction::Update(n) => format!("{lib}.updateItem({});", q(n)),
        LibraryAction::NewFolder => format!("{lib}.newFolder();"),
        LibraryAction::NewVideo(n) => format!("{lib}.addNewItem(\"video\", {});", q(n)),
        LibraryAction::MoveToFolder(f, names, replace) => names
            .iter()
            .map(|n| format!("{lib}.moveToFolder({}, {}, {replace});", q(f), q(n)))
            .collect::<Vec<_>>()
            .join("\n"),
        LibraryAction::ScaleGrid(n, g) => format!(
            "{lib}.selectItem({});\n{lib}.setItemProperty(\"scalingGridRect\", {});",
            q(n),
            grid_rect(g)
        ),
        LibraryAction::Properties(n, kind, link, grid) => {
            let mut s = format!(
                "{lib}.selectItem({});\n{lib}.setItemProperty(\"symbolType\", {});",
                q(n),
                q(symbol_type(*kind))
            );
            s += &format!(
                "\n{lib}.setItemProperty(\"linkageExportForAS\", {});",
                link.export_for_as
            );
            s += &format!(
                "\n{lib}.setItemProperty(\"linkageImportForRS\", {});",
                link.import_for_rs && !link.export_for_as
            );
            // The rest as Convert to Symbol's (without its selectItem).
            let rest = convert_linkage(n, link, None);
            if let Some((_, tail)) = rest.split_once('\n') {
                s += "\n";
                s += tail;
            }
            match grid {
                Some(Some(g)) => {
                    s += &format!(
                        "\n{lib}.setItemProperty(\"scalingGridRect\", {});",
                        grid_rect(g)
                    )
                }
                Some(None) => s += &format!("\n{lib}.setItemProperty(\"scalingGrid\", false);"),
                None => {}
            }
            s
        }
    })
}

/// Convert to Symbol's Advanced settings on the new symbol `name`, as item properties.
pub fn convert_linkage(
    name: &str,
    l: &ide_command::library::ConvertLinkage,
    grid: Option<ide_command::library::ScaleGrid>,
) -> String {
    let lib = format!("{DOC}.library");
    let mut s = format!("{lib}.selectItem({});", q(name));
    let mut set = |k: &str, v: String| s += &format!("\n{lib}.setItemProperty(\"{k}\", {v});");
    if l.export_for_as {
        set("linkageExportForAS", "true".into());
        if l.export_for_rs {
            set("linkageExportForRS", "true".into());
        }
    } else if l.import_for_rs {
        set("linkageImportForRS", "true".into());
    }
    if l.export_for_as || l.import_for_rs {
        if !l.export_in_first_frame || l.import_for_rs {
            set("linkageExportInFirstFrame", "false".into());
        }
        if !l.identifier.is_empty() {
            set("linkageIdentifier", q(&l.identifier));
        }
        if !l.class_name.is_empty() {
            set("linkageClassName", q(&l.class_name));
        }
        if !l.base_class.is_empty() && l.export_for_as {
            set("linkageBaseClass", q(&l.base_class));
        }
        if !l.url.is_empty() && (l.export_for_rs || l.import_for_rs) {
            set("linkageURL", q(&l.url));
        }
    }
    if let Some(g) = grid {
        set("scalingGridRect", grid_rect(&g));
    }
    s
}

/// 9-slice guides as JSFL's `scalingGridRect` object.
fn grid_rect(g: &ide_command::library::ScaleGrid) -> String {
    format!(
        "{{left:{}, top:{}, right:{}, bottom:{}}}",
        g[0], g[1], g[2], g[3]
    )
}

pub fn symbol_type(k: ide_command::symbol::Kind) -> &'static str {
    k.attr().unwrap_or("movie clip")
}

pub fn registration(r: ide_command::symbol::Registration) -> &'static str {
    match (r.row, r.col) {
        (0, 0) => "top left",
        (0, 1) => "top center",
        (0, _) => "top right",
        (1, 0) => "center left",
        (1, 1) => "center",
        (1, _) => "center right",
        (_, 0) => "bottom left",
        (_, 1) => "bottom center",
        _ => "bottom right",
    }
}

/// Modify ▸ Align and the Align panel.
pub fn align(op: ide_command::align::Op, to_stage: bool) -> String {
    use ide_command::align::{Edge, Op};
    let edge = |e: Edge| match e {
        Edge::Left => "left",
        Edge::HCenter => "horizontal center",
        Edge::Right => "right",
        Edge::Top => "top",
        Edge::VCenter => "vertical center",
        Edge::Bottom => "bottom",
    };
    match op {
        Op::Align(e) => format!("{DOC}.align({}, {to_stage});", q(edge(e))),
        Op::Distribute(e) => format!("{DOC}.distribute({}, {to_stage});", q(edge(e))),
        Op::Match(w, h) => format!("{DOC}.match({w}, {h}, {to_stage});"),
        Op::Space(v) => format!(
            "{DOC}.space({}, {to_stage});",
            q(if v { "vertical" } else { "horizontal" })
        ),
    }
}

/// Modify ▸ Transform.
pub fn transform(op: ide_command::transform::Op) -> String {
    use ide_command::transform::Op;
    match op {
        Op::Rotate(d) => format!("{DOC}.rotateSelection({});", n(d)),
        Op::Scale(x, y) => format!("{DOC}.scaleSelection({}, {});", n(x), n(y)),
        Op::ScaleRotate(k, d) => format!(
            "{DOC}.scaleSelection({}, {});\n{DOC}.rotateSelection({});",
            n(k),
            n(k),
            n(d)
        ),
        Op::Skew(x, y) => format!("{DOC}.skewSelection({}, {});", n(x), n(y)),
        Op::Matrix([a, b, c, d]) => format!(
            "{DOC}.transformSelection({}, {}, {}, {});",
            n(a),
            n(b),
            n(c),
            n(d)
        ),
        Op::RemoveTransform => format!("{DOC}.resetTransformation();"),
    }
}

/// A document method call, e.g. `call_doc("duplicateSelection()")`.
pub fn call_doc(call: &str) -> String {
    format!("{DOC}.{call};")
}

/// An Accessibility panel field: on the document (`count` 0) or the selected elements.
pub fn accessibility(f: &ide_command::accessibility::Field, count: usize) -> String {
    use ide_command::accessibility::Field;
    let (name, v) = match f {
        Field::Accessible(b) => ("silent", (!b).to_string()),
        Field::Children(b) => ("forceSimple", (!b).to_string()),
        Field::AutoLabel(b) => ("autoLabel", b.to_string()),
        Field::Name(t) => ("accName", q(t)),
        Field::Description(t) => ("description", q(t)),
        Field::Shortcut(t) => ("shortcut", q(t)),
        Field::TabIndex(n) => ("tabIndex", n.to_string()),
    };
    match count {
        0 => format!("{DOC}.{name} = {v};"),
        1 => format!("{DOC}.selection[0].{name} = {v};"),
        _ => format!(
            "var sel = {DOC}.selection;\nfor (var i = 0; i < sel.length; i++) sel[i].{name} = {v};"
        ),
    }
}

/// Selected element `k` given instance name `name` (the Accessibility panel's names).
pub fn selection_name(k: usize, name: &str) -> String {
    format!("{DOC}.selection[{k}].name = {};", q(name))
}

/// A component parameter (index `i` in the first instance's list) set on the selected
/// instances: by name when there are several, whose lists may differ.
pub fn component_param(i: usize, name: &str, value: &str, count: usize) -> String {
    // A number only where it is written as JavaScript writes it: `007` and `1e3` are text.
    let number = value.len() <= 15
        && value
            .parse::<f64>()
            .is_ok_and(|x| x.is_finite() && x.to_string() == value && value != "-0");
    let v = match value {
        "true" | "false" => value.to_owned(),
        _ if number => value.to_owned(),
        _ => q(value),
    };
    if count == 1 {
        format!("{DOC}.selection[0].parameters[{i}].value = {v};")
    } else {
        format!(
            "var sel = {DOC}.selection;\nfor (var i = 0; i < sel.length; i++) {{\n\tvar p = sel[i].parameters || [];\n\tfor (var j = 0; j < p.length; j++) if (p[j].name == {}) p[j].value = {v};\n}}",
            q(name)
        )
    }
}

/// The first selected element's matrix.
pub fn element_matrix(m: &[f64; 6]) -> String {
    let [a, b, c, d, tx, ty] = m.map(n);
    format!("{DOC}.selection[0].matrix = {{a:{a}, b:{b}, c:{c}, d:{d}, tx:{tx}, ty:{ty}}};")
}

/// `body` for each selected element, `el`.
pub fn each_element(body: &str) -> String {
    format!(
        "var sel = {DOC}.selection;\nfor (var i = 0; i < sel.length; i++) {{\n\tvar el = sel[i];\n\t{}\n}}",
        body.replace('\n', "\n\t")
    )
}

/// `body` for each of the `count` selected elements, the selection put back: `d` is the
/// document, with one of them selected.
fn each_selected(count: usize, body: &str) -> String {
    if count == 1 {
        return format!("var d = {DOC};\n{body}");
    }
    format!(
        "var d = {DOC};\nvar sel = d.selection;\nfor (var i = 0; i < sel.length; i++) {{\n\td.selection = [sel[i]];\n\t{}\n}}\nd.selection = sel;",
        body.replace('\n', "\n\t")
    )
}

/// A scene edit made on scene `current`.
pub fn scene(a: &crate::session::SceneAction, current: usize) -> String {
    use crate::session::SceneAction as S;
    match a {
        S::Add => format!("{DOC}.addNewScene();"),
        S::Duplicate => format!("{DOC}.duplicateScene();"),
        S::Delete => format!("{DOC}.deleteScene();"),
        // JSFL renames the current scene.
        S::Rename(i, name) if *i == current => format!("{DOC}.renameScene({});", q(name)),
        S::Rename(i, name) => format!(
            "{DOC}.editScene({i});\n{DOC}.renameScene({});\n{DOC}.editScene({current});",
            q(name)
        ),
        S::Reorder(from, before) => format!("{DOC}.reorderScene({from}, {before});"),
    }
}

/// A Transform panel field set on the selection (`count` elements).
pub fn transform_prop(prop: ide_command::transform::Prop, v: f64, count: usize) -> String {
    use ide_command::transform::Prop;
    let name = match prop {
        Prop::Rotation => "rotation",
        Prop::ScaleX => "scaleX",
        Prop::ScaleY => "scaleY",
        Prop::SkewX => "skewX",
        Prop::SkewY => "skewY",
    };
    if count == 1 {
        format!("{DOC}.selection[0].{name} = {};", n(v))
    } else {
        format!(
            "var sel = {DOC}.selection;\nfor (var i = 0; i < sel.length; i++) sel[i].{name} = {};",
            n(v)
        )
    }
}

/// Modify ▸ Shape.
pub fn shape(op: ide_command::ShapeOp) -> String {
    use ide_command::ShapeOp;
    let dir = |inset: bool| q(if inset { "inset" } else { "expand" });
    match op {
        ShapeOp::Smooth => format!("{DOC}.smoothSelection();"),
        ShapeOp::Straighten => format!("{DOC}.straightenSelection();"),
        ShapeOp::AdvancedSmooth {
            below,
            above,
            strength,
        } => {
            let o = |v: Option<f64>| v.map_or_else(|| "null".to_owned(), n);
            format!(
                "{DOC}.advancedSmoothSelection({}, {}, {});",
                o(below),
                o(above),
                n(strength)
            )
        }
        ShapeOp::AdvancedStraighten { strength } => {
            format!("{DOC}.advancedStraightenSelection({});", n(strength))
        }
        ShapeOp::Optimize { strength, multiple } => {
            format!("{DOC}.optimizeCurves({}, {multiple});", n(strength))
        }
        ShapeOp::Expand { distance, inset } => {
            format!("{DOC}.expandFill({}, {});", n(distance), dir(inset))
        }
        ShapeOp::Soften {
            distance,
            steps,
            inset,
        } => format!(
            "{DOC}.softenFillEdges({}, {steps}, {});",
            n(distance),
            dir(inset)
        ),
    }
}

/// A document method with no arguments (`deleteSelection`, `group`, …).
pub fn doc(method: &str) -> String {
    format!("{DOC}.{method}();")
}

/// A document method with arguments already written as JavaScript.
pub fn doc_call(method: &str, args: &[String]) -> String {
    format!("{DOC}.{method}({});", args.join(", "))
}

/// A filter operation on `count` selected elements as JSFL: its document method, or
/// `setFilters` with what changes.
pub fn filters(op: &ide_command::filters::Op, count: usize) -> String {
    use ide_command::filters::{Op, Value, jsfl_of};
    let i = |v: usize| v.to_string();
    let all = |fs: &[ide_model::style::Filter]| {
        let v: Vec<String> = fs.iter().map(ide_jsfl::edit::filter_source).collect();
        format!("[{}]", v.join(", "))
    };
    match op {
        Op::Add(k) => doc_call("addFilter", &[q(jsfl_of(k).unwrap_or(k))]),
        Op::Remove(k) => doc_call("removeFilter", &[i(*k)]),
        Op::RemoveAll => doc("removeAllFilters"),
        Op::Order(a, b) => doc_call("changeFilterOrder", &[i(*a), i(*b)]),
        Op::Enable(k, true) => doc_call("enableFilter", &[i(*k)]),
        Op::Enable(k, false) => doc_call("disableFilter", &[i(*k)]),
        Op::EnableAll(true) => doc("enableAllFilters"),
        Op::EnableAll(false) => doc("disableAllFilters"),
        Op::DisableOthers(k) => doc_call("disableOtherFilters", &[i(*k)]),
        Op::Property(k, name, v) => {
            let v = match v {
                Value::Num(x) => n(*x),
                Value::Str(s) => q(s),
                Value::Bool(b) => b.to_string(),
                Value::Gradient(g) => ide_jsfl::edit::gradient_source(g),
            };
            doc_call("setFilterProperty", &[q(name), i(*k), v])
        }
        // (A new one in its place: as `setFilters`' it could pass for the tween's first.)
        Op::Reset(k) => each_selected(
            count,
            &format!(
                "var f = d.getFilters();\nd.removeFilter({k});\nd.addFilter(f[{k}].name);\nd.changeFilterOrder(f.length - 1, {k});"
            ),
        ),
        Op::Append(fs) => each_selected(
            count,
            &format!("d.setFilters(d.getFilters().concat({}));", all(fs)),
        ),
        Op::Set(fs) => doc_call("setFilters", &[all(fs)]),
    }
}

/// The steps' JSFL, one script; and how many steps had none.
pub fn script(steps: &[ide_command::Step]) -> (String, usize) {
    let mut out = String::new();
    let mut missing = 0;
    for s in steps {
        match &s.jsfl {
            Some(j) => {
                out.push_str(j.trim_end());
                out.push('\n');
            }
            None => missing += 1,
        }
    }
    (out, missing)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Values that read as another number stay text.
    #[test]
    fn parameter_values() {
        for (v, js) in [
            ("007", "\"007\""),
            ("1e3", "\"1e3\""),
            ("5.0", "\"5.0\""),
            ("NaN", "\"NaN\""),
            ("12", "12"),
            ("-1.5", "-1.5"),
            ("true", "true"),
        ] {
            let s = component_param(2, "p", v, 1);
            assert!(s.ends_with(&format!("parameters[2].value = {js};")), "{s}");
        }
    }

    #[test]
    fn literals() {
        assert_eq!(q("a\"b\\\n"), "\"a\\\"b\\\\\\n\"");
        assert_eq!(n(3.0), "3");
        assert_eq!(n(-2.5), "-2.5");
    }
}
