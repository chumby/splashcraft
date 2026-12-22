//! Extensible tools (J3, PLAN §12a): a `Tools/*.jsfl` script whose `configureTool`,
//! `activate`, `mouseDown`, `mouseMove`, `mouseUp`, … the host calls ([`crate::Engine`]),
//! with `fl.tools` (the pointer and keys, `activeTool`), `fl.drawingLayer` (a preview the
//! host draws on the stage while dragging) and the tool's options (a `<properties>` file
//! whose values become `activeTool` properties).

use boa_engine::{Context, JsResult, JsString, JsValue};
use serde_json::{Value, json};

use crate::{arg_string, with_state};

/// What `configureTool` set with `activeTool.set…`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ToolConfig {
    /// `setToolName`: the name in `toolConfig.xml` (e.g. `polystar`).
    pub name: String,
    pub icon: String,
    pub menu: String,
    pub tooltip: String,
    /// `setOptionsFile`: the options file's name (next to the script).
    pub options_file: String,
    /// `setPI`: the Property inspector shown (`shape`, `text`, `movie`, …).
    pub pi: String,
    pub transform_handles: bool,
    /// `toolObj.position`: its place among the Tools panel's tools (the app sets it).
    pub position: i32,
    /// `showPIControl(control, false)`: the Property inspector's controls hidden.
    pub pi_hidden: Vec<String>,
    /// `enablePIControl(control, false)`: its controls greyed.
    pub pi_disabled: Vec<String>,
}

/// The pointer and keys, as `fl.tools` reports them (stage pixels).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ToolInput {
    pub pen_loc: (f64, f64),
    pub pen_down_loc: (f64, f64),
    pub mouse_down: bool,
    pub shift: bool,
    pub alt: bool,
    pub ctl: bool,
    /// The last key pressed (`getKeyDown`).
    pub key: String,
}

/// A drawing-layer command (stage pixels).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Draw {
    MoveTo(f64, f64),
    LineTo(f64, f64),
    CurveTo(f64, f64, f64, f64),
    CubicTo(f64, f64, f64, f64, f64, f64),
    /// `setColor`: 0xRRGGBB.
    Color(u32),
}

/// One option from a tool's options file (`<property name variable type …/>`).
#[derive(Debug, Clone, PartialEq)]
pub struct ToolOption {
    pub label: String,
    /// The `activeTool` property it sets.
    pub variable: String,
    pub kind: OptionKind,
}

#[derive(Debug, Clone, PartialEq)]
pub enum OptionKind {
    /// A choice among strings (`type="Strings"`, `list`); the value is the chosen string.
    Strings(Vec<String>),
    /// A number (`Number`: whole, `Double`) between `min` and `max`.
    Number {
        min: f64,
        max: f64,
        whole: bool,
    },
    Boolean,
    /// Free text (`Color` and others are kept as strings).
    Text,
}

/// An option's value.
#[derive(Debug, Clone, PartialEq)]
pub enum OptionValue {
    Text(String),
    Number(f64),
    Bool(bool),
}

impl OptionValue {
    pub fn to_json(&self) -> Value {
        match self {
            Self::Text(s) => json!(s),
            Self::Number(n) => json!(n),
            Self::Bool(b) => json!(b),
        }
    }
}

/// An extensible tool's state in its engine.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolState {
    pub config: ToolConfig,
    pub input: ToolInput,
    /// What the drawing layer shows now (the last frame, or the drawing so far).
    pub preview: Vec<Draw>,
    /// Drawing since `beginFrame`.
    frame: Vec<Draw>,
    in_frame: bool,
    /// `setCursor`'s cursor number.
    pub cursor: i32,
    /// `document.viewMatrix`: the edited timeline's matrix on the stage.
    pub view_matrix: [f64; 6],
    /// How far `snapPoint` reaches, in the edited timeline's pixels (the host sets it for
    /// its zoom).
    pub snap_reach: f64,
}

impl Default for ToolState {
    fn default() -> Self {
        Self {
            config: ToolConfig::default(),
            input: ToolInput::default(),
            preview: Vec::new(),
            frame: Vec::new(),
            in_frame: false,
            cursor: 0,
            view_matrix: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            snap_reach: ide_command::snap::REACH,
        }
    }
}

/// Parses a tool options file (`<properties><property …/></properties>`) into the
/// options and their default values.
pub fn parse_options(xml: &str) -> Vec<(ToolOption, OptionValue)> {
    let Ok(root) = ide_xfl::xml::parse(xml.trim_start_matches('\u{feff}').as_bytes()) else {
        return Vec::new();
    };
    let attr = |e: &ide_xfl::xml::Element, k: &str| -> Option<String> {
        e.attrs
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(k))
            .map(|(_, v)| v.clone())
    };
    root.children
        .iter()
        .filter_map(|n| match n {
            ide_xfl::xml::Node::Element(e) if e.name.eq_ignore_ascii_case("property") => Some(e),
            _ => None,
        })
        .filter_map(|e| {
            let variable = attr(e, "variable")?;
            let label = attr(e, "name")
                .unwrap_or_else(|| variable.clone())
                .trim()
                .trim_end_matches(':')
                .trim()
                .to_owned();
            let default = attr(e, "defaultValue").unwrap_or_default();
            let num = |k: &str, d: f64| attr(e, k).and_then(|v| v.parse().ok()).unwrap_or(d);
            let kind_name = attr(e, "type").unwrap_or_default().to_ascii_lowercase();
            let (kind, value) = match kind_name.as_str() {
                "strings" | "list" => {
                    let list: Vec<String> = attr(e, "list")
                        .unwrap_or_default()
                        .split(',')
                        .map(|s| s.trim().to_owned())
                        .collect();
                    // The default is the chosen item's index.
                    let i: usize = default.trim().parse().unwrap_or(0);
                    let v = list.get(i).cloned().unwrap_or_default();
                    (OptionKind::Strings(list), OptionValue::Text(v))
                }
                "number" | "double" | "integer" => (
                    OptionKind::Number {
                        min: num("min", f64::MIN),
                        max: num("max", f64::MAX),
                        whole: kind_name != "double",
                    },
                    OptionValue::Number(default.trim().parse().unwrap_or(0.0)),
                ),
                "boolean" => (
                    OptionKind::Boolean,
                    OptionValue::Bool(default.trim().eq_ignore_ascii_case("true")),
                ),
                _ => (OptionKind::Text, OptionValue::Text(default)),
            };
            Some((
                ToolOption {
                    label,
                    variable,
                    kind,
                },
                value,
            ))
        })
        .collect()
}

fn ok(v: Value) -> JsResult<JsValue> {
    Ok(JsValue::from(JsString::from(v.to_string().as_str())))
}

/// `__tools(op, json)`: `fl.tools` and `activeTool` calls; returns JSON.
pub fn host_tools(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let op = arg_string(args, 0, ctx)?;
    let v: Value = serde_json::from_str(&arg_string(args, 1, ctx)?).unwrap_or(Value::Null);
    let r = with_state(|s| {
        // `snapPoint`: the point snapped as View ▸ Snapping says, to what is on the
        // document's current frame.
        if op == "snapPoint" {
            let n = |k: &str| v.get(k).and_then(Value::as_f64).unwrap_or(0.0);
            let (x, y) = (n("x"), n("y"));
            let doc = v.get("doc").and_then(Value::as_u64).map(|i| i as usize);
            let p = doc
                .and_then(|i| s.docs.get(i)?.as_ref())
                .map_or((x, y), |d| {
                    ide_command::snap::Snapper::new(
                        &d.doc,
                        &d.state.timeline,
                        d.state.frame,
                        &[],
                        &ide_command::ViewSettings::of(&d.doc),
                    )
                    .snap((x, y), s.tool.snap_reach)
                });
            return json!({"x": p.0, "y": p.1});
        }
        let t = &mut s.tool;
        let text = || v.as_str().unwrap_or_default().to_owned();
        match op.as_str() {
            "input" => {
                let i = &t.input;
                json!({
                    "penLoc": {"x": i.pen_loc.0, "y": i.pen_loc.1},
                    "penDownLoc": {"x": i.pen_down_loc.0, "y": i.pen_down_loc.1},
                    "mouseIsDown": i.mouse_down,
                    "shiftIsDown": i.shift,
                    "altIsDown": i.alt,
                    "ctlIsDown": i.ctl,
                    "key": i.key,
                })
            }
            "viewMatrix" => {
                let m = t.view_matrix;
                json!({"a": m[0], "b": m[1], "c": m[2], "d": m[3], "tx": m[4], "ty": m[5]})
            }
            "setToolName" => {
                t.config.name = text();
                Value::Null
            }
            "setIcon" => {
                t.config.icon = text();
                Value::Null
            }
            "setMenuString" => {
                t.config.menu = text();
                Value::Null
            }
            "setToolTip" => {
                t.config.tooltip = text();
                Value::Null
            }
            "setOptionsFile" => {
                t.config.options_file = text();
                Value::Null
            }
            "setPI" => {
                t.config.pi = text();
                Value::Null
            }
            "showTransformHandles" => {
                t.config.transform_handles = v.as_bool().unwrap_or(false);
                Value::Null
            }
            "position" => json!(t.config.position),
            // [control, on]: hidden or greyed controls, by name.
            "showPIControl" | "enablePIControl" => {
                let name = v.get(0).and_then(Value::as_str).unwrap_or("").to_owned();
                let on = v.get(1).and_then(Value::as_bool).unwrap_or(true);
                let list = if op == "showPIControl" {
                    &mut t.config.pi_hidden
                } else {
                    &mut t.config.pi_disabled
                };
                list.retain(|c| *c != name);
                if !on && !name.is_empty() {
                    list.push(name);
                }
                Value::Null
            }
            "setCursor" => {
                t.cursor = v.as_i64().unwrap_or(0) as i32;
                Value::Null
            }
            _ => Value::Null,
        }
    })
    .unwrap_or(Value::Null);
    ok(r)
}

/// `__draw(op, json)`: the drawing layer. `beginFrame` starts a new picture (shown at
/// `endFrame`); outside frames the drawing shows as it goes; `beginDraw`/`endDraw` clear it.
pub fn host_draw(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let op = arg_string(args, 0, ctx)?;
    let v: Value = serde_json::from_str(&arg_string(args, 1, ctx)?).unwrap_or(Value::Null);
    let n = |i: usize| v.get(i).and_then(Value::as_f64).unwrap_or(0.0);
    with_state(|s| {
        let t = &mut s.tool;
        let cmd = match op.as_str() {
            "beginDraw" | "endDraw" => {
                t.preview.clear();
                t.frame.clear();
                t.in_frame = false;
                None
            }
            "beginFrame" => {
                t.frame.clear();
                t.in_frame = true;
                None
            }
            "endFrame" => {
                t.preview = std::mem::take(&mut t.frame);
                t.in_frame = false;
                None
            }
            "moveTo" => Some(Draw::MoveTo(n(0), n(1))),
            "lineTo" => Some(Draw::LineTo(n(0), n(1))),
            "curveTo" => Some(Draw::CurveTo(n(0), n(1), n(2), n(3))),
            "cubicCurveTo" => Some(Draw::CubicTo(n(0), n(1), n(2), n(3), n(4), n(5))),
            "setColor" => {
                let c = v.get(0).cloned().unwrap_or(Value::Null);
                let rgb = match &c {
                    Value::String(h) => {
                        u32::from_str_radix(h.trim_start_matches('#').trim_start_matches("0x"), 16)
                            .unwrap_or(0)
                    }
                    other => other.as_u64().unwrap_or(0) as u32,
                };
                Some(Draw::Color(rgb & 0xFF_FFFF))
            }
            _ => None,
        };
        if let Some(c) = cmd {
            if t.in_frame {
                t.frame.push(c);
            } else {
                t.preview.push(c);
            }
        }
    });
    ok(Value::Null)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Legacy 5.5's PolyStar options file, as it ships.
    #[test]
    fn parses_polystar_options() {
        let o = parse_options(
            r#"<properties>
	<property name="Style: "            variable="style"  list="polygon,star"  defaultValue="0"  type="Strings"  />
	<property name="Number of Sides: "  variable="nsides" min="3" max="32"     defaultValue="5"  type="Number"   />
	<property name="Star point size: "  variable="pointParam" min="0" max="1"     defaultValue=".5"  type="Double"   />
</properties>"#,
        );
        assert_eq!(o.len(), 3);
        assert_eq!(o[0].0.label, "Style");
        assert_eq!(o[0].1, OptionValue::Text("polygon".into()));
        assert_eq!(
            o[1].0.kind,
            OptionKind::Number {
                min: 3.0,
                max: 32.0,
                whole: true
            }
        );
        assert_eq!(o[1].1, OptionValue::Number(5.0));
        assert_eq!(o[2].1, OptionValue::Number(0.5));
    }

    fn input(e: &mut crate::Engine, at: (f64, f64), down: bool) {
        let t = e.tool().unwrap();
        t.input.pen_loc = at;
        if down && !t.input.mouse_down {
            t.input.pen_down_loc = at;
        }
        t.input.mouse_down = down;
    }

    fn engine(script: &str) -> crate::Engine {
        let mut e = crate::Engine::new(
            Box::new(crate::LocalFiles),
            None,
            vec![("t.fla".into(), ide_model::Document::new_blank("t"))],
            Default::default(),
        );
        e.eval(script).unwrap();
        e
    }

    /// A tool's callbacks with the pointer: configureTool sets its name and options, the
    /// drag draws a preview frame by frame, mouseUp makes the shape (one History step).
    #[test]
    fn a_tool_draws_and_makes_a_shape() {
        let mut e = engine(
            r#"var start;
            function configureTool() {
              var t = fl.tools.activeTool;
              t.setToolName("box"); t.setMenuString("Box Tool"); t.setToolTip("Box");
              t.setOptionsFile("Box.xml"); t.setPI("shape");
            }
            function notifySettingsChanged() { fl.trace("size " + fl.tools.activeTool.size); }
            function mouseDown() { fl.drawingLayer.beginDraw(); start = fl.tools.snapPoint(fl.tools.penDownLoc); }
            function mouseMove(p) {
              if (!fl.tools.mouseIsDown) return;
              fl.drawingLayer.beginFrame();
              fl.drawingLayer.moveTo(start.x, start.y);
              fl.drawingLayer.lineTo(p.x, start.y); fl.drawingLayer.lineTo(p.x, p.y);
              fl.drawingLayer.lineTo(start.x, p.y); fl.drawingLayer.lineTo(start.x, start.y);
              fl.drawingLayer.endFrame();
            }
            function mouseUp() {
              fl.drawingLayer.endDraw();
              var p = fl.tools.penLoc, path = fl.drawingLayer.newPath();
              path.addPoint(start.x, start.y); path.addPoint(p.x, start.y);
              path.addPoint(p.x, p.y); path.addPoint(start.x, p.y); path.close();
              path.makeShape();
            }"#,
        );
        assert!(e.call("configureTool", &[]).unwrap());
        let c = e.tool().unwrap().config.clone();
        assert_eq!(
            (c.name.as_str(), c.menu.as_str(), c.options_file.as_str()),
            ("box", "Box Tool", "Box.xml")
        );
        e.set_tool_option("size", &OptionValue::Number(4.0))
            .unwrap();
        e.call("notifySettingsChanged", &[]).unwrap();
        assert_eq!(e.take().output, "size 4\n");
        assert!(!e.call("keyDown", &[]).unwrap(), "no keyDown in this tool");
        input(&mut e, (10.0, 20.0), true);
        e.call("mouseDown", &[]).unwrap();
        input(&mut e, (60.0, 50.0), true);
        e.call("mouseMove", &[json!({"x": 60.0, "y": 50.0})])
            .unwrap();
        let preview = e.tool().unwrap().preview.clone();
        assert_eq!(preview.first(), Some(&Draw::MoveTo(10.0, 20.0)));
        assert_eq!(preview.len(), 5);
        assert!(e.take().steps.is_empty(), "nothing made while dragging");
        input(&mut e, (60.0, 50.0), false);
        e.call("mouseUp", &[]).unwrap();
        assert!(e.tool().unwrap().preview.is_empty());
        let out = e.take();
        assert_eq!(out.steps.len(), 1, "{}", out.output);
        let doc = &out.documents[0].1;
        let shapes = doc
            .scenes()
            .next()
            .unwrap()
            .layers
            .as_ref()
            .unwrap()
            .iter()
            .next()
            .unwrap()
            .frames
            .as_ref()
            .unwrap()
            .iter()
            .next()
            .unwrap()
            .elements
            .as_ref()
            .unwrap()
            .items
            .len();
        assert_eq!(shapes, 1);
    }

    /// Legacy 5.5's own PolyStar tool (its script, kept out of the repository): its options and a
    /// drag make a 5-sided polygon. `snapPoint` snaps to what is on the frame (object snapping, a
    /// rectangle's corner) within its reach, and leaves a point far from everything alone.
    #[test]
    fn snap_point_snaps_to_objects() {
        let mut e = engine(
            r#"var d = fl.getDocumentDOM();
            d.addNewRectangle({left: 10, top: 20, right: 110, bottom: 70}, 0);
            d.selectNone();
            function near() { var p = fl.tools.snapPoint({x: 112, y: 21}); return p.x + "," + p.y; }
            function far() { var p = fl.tools.snapPoint({x: 300, y: 300}); return p.x + "," + p.y; }
            function trace2() { fl.trace(near() + " " + far()); }"#,
        );
        e.call("trace2", &[]).unwrap();
        assert_eq!(e.take().output.trim(), "110,20 300,300");
        e.tool().unwrap().snap_reach = 1.0;
        e.call("trace2", &[]).unwrap();
        assert_eq!(e.take().output.trim(), "112,21 300,300", "out of reach");
    }
}
