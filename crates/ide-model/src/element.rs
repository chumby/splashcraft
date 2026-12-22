//! Page elements: what frames, groups and symbols contain (`<elements>`).

use crate::attrs;
use crate::geom::{ColorTransform, Matrix, Point};
use crate::node::{List, Wrapped, XmlNode, opt_list, opt_wrapped};
use crate::style::{FillStyle, Filter, StrokeStyle};
use crate::xmlmap::{Extra, Meta, R, W};
use ide_xfl::xml::{Element, Node};

/// A text-only element such as `<characters>`. Falls back to keeping the source element when
/// it holds anything but plain text.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TextValue {
    pub name: String,
    pub text: String,
    pub meta: Meta,
    pub extra: Extra,
}

impl XmlNode for TextValue {
    fn accepts(_: &str) -> bool {
        true
    }
    fn from_xml(e: &Element) -> Self {
        let mut r = R::new(e);
        let plain = e.children.iter().all(|n| matches!(n, Node::Text(_)));
        let text = if plain {
            r.all_children();
            e.text()
        } else {
            String::new()
        };
        let (meta, extra) = r.finish();
        Self {
            name: e.name.clone(),
            text,
            meta,
            extra,
        }
    }
    fn to_xml(&self) -> Element {
        let mut w = W::new(&self.name, &self.meta);
        if !self.text.is_empty() {
            w.node(Node::Text(self.text.clone()));
        }
        w.finish(&self.extra)
    }
}

attrs! {
    /// `<Edge>`: one run of edges with its fill styles on either side and its stroke style.
    /// `edges` is the XFL edge string (`!x y|x y[cx cy x y`); `cubics` the cubic source data.
    pub struct Edge {
        fill_style0: u32 = "fillStyle0",
        fill_style1: u32 = "fillStyle1",
        stroke_style: u32 = "strokeStyle",
        edges: String = "edges",
        cubics: String = "cubics",
    }
}
crate::geom::leaf_node!(Edge, "Edge");

attrs! {
    /// `<DOMShape>`: merge-drawing or drawing-object shape.
    pub struct Shape {
        // Modify ▸ Arrange ▸ Lock: first, as on groups, text and bitmaps.
        locked: bool = "locked",
        is_drawing_object: bool = "isDrawingObject",
        is_floating: bool = "isFloating",
        selected: bool = "selected",
    }
    children {
        matrix: Option<Wrapped<Matrix>>,
        transformation_point: Option<Wrapped<Point>>,
        fills: Option<List<FillStyle>>,
        strokes: Option<List<StrokeStyle>>,
        edges: Option<List<Edge>>,
        /// For Modify ▸ Combine Objects ▸ Delete Envelope: kept while the document is open and
        /// never saved, as in legacy 5.5.
        unbent: Option<std::sync::Arc<Unbent>>,
    }
}

/// What a drawing object was before its first envelope (or distortion).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Unbent {
    /// The shape then, its matrix relative to the bent one's.
    pub shape: Shape,
    /// The edges the envelope left: once something else has changed them, there is no way
    /// back.
    pub bent: Option<List<Edge>>,
}

impl XmlNode for Shape {
    fn accepts(name: &str) -> bool {
        name == "DOMShape"
    }
    fn from_xml(e: &Element) -> Self {
        let mut s = Self::default();
        let mut r = R::new(e);
        s.read_attrs(&mut r);
        s.matrix = opt_wrapped(&mut r, "matrix");
        s.transformation_point = opt_wrapped(&mut r, "transformationPoint");
        s.fills = opt_list(&mut r, "fills");
        s.strokes = opt_list(&mut r, "strokes");
        s.edges = opt_list(&mut r, "edges");
        (s.meta, s.extra) = r.finish();
        s
    }
    fn to_xml(&self) -> Element {
        let mut w = W::new("DOMShape", &self.meta);
        self.write_attrs(&mut w);
        if let Some(m) = &self.matrix {
            w.child(m.write());
        }
        if let Some(p) = &self.transformation_point {
            w.child(p.write());
        }
        if let Some(l) = &self.fills {
            w.child(l.write());
        }
        if let Some(l) = &self.strokes {
            w.child(l.write());
        }
        if let Some(l) = &self.edges {
            w.child(l.write());
        }
        w.finish(&self.extra)
    }
}

attrs! {
    /// `<DOMSymbolInstance>`: a placed symbol (movie clip, button or graphic).
    pub struct SymbolInstance {
        library_item_name: String = "libraryItemName",
        // Modify ▸ Arrange ▸ Lock (legacy 5.5 writes it after libraryItemName).
        locked: bool = "locked",
        name: String = "name",
        selected: bool = "selected",
        // A 3D instance's matrix (16 numbers, translation in twips), after its `<matrix>` or in
        // place of it, and the 3D Rotation tool's angles, after libraryItemName and `selected`.
        matrix_3d: String = "matrix3D",
        rotation_x: f64 = "rotationX",
        rotation_y: f64 = "rotationY",
        rotation_z: f64 = "rotationZ",
        // Before the accessibility attributes.
        cache_as_bitmap: bool = "cacheAsBitmap",
        // Accessibility, after `selected` and before `symbolType`.
        acc_name: String = "accName",
        description: String = "description",
        shortcut: String = "shortcut",
        tab_index: u32 = "tabIndex",
        silent: bool = "silent",
        force_simple: bool = "forceSimple",
        has_accessible_data: bool = "hasAccessibleData",
        // `symbolType firstFrame loop`, as in the corpus.
        symbol_type: String = "symbolType",
        first_frame: u32 = "firstFrame",
        loop_mode: String = "loop",
        // Track as Menu Item (buttons), after `symbolType` (scenario pi_track_menu).
        track_as_menu: bool = "trackAsMenu",
        // After `selected`, as legacy 5.5 writes it (corpus, job m7-filters).
        blend_mode: String = "blendMode",
        center_point_3d_x: f64 = "centerPoint3DX",
        center_point_3d_y: f64 = "centerPoint3DY",
        center_point_3d_z: f64 = "centerPoint3DZ",
        // Render: Export as Bitmap; Display ▸ Visible off (scenarios pi_render_export,
        // pi_hidden: after the 3D centre).
        export_as_bitmap: bool = "exportAsBitmap",
        // Export as Bitmap's background: Opaque writes `bits32="false"` after `exportAsBitmap`.
        bits32: bool = "bits32",
        is_visible: bool = "isVisible",
    }
    children {
        matrix: Option<Wrapped<Matrix>>,
        transformation_point: Option<Wrapped<Point>>,
        color: Option<Wrapped<ColorTransform>>,
        /// Export as Bitmap's Opaque background colour, `<MatteColor color="#FF0000"/>` after
        /// `<color>` (none for white).
        matte_color: Option<Element>,
        filters: Option<List<Filter>>,
        /// `<Actionscript>` (button and clip event handlers), kept as XML.
        actionscript: Option<Element>,
    }
}

impl SymbolInstance {
    /// Export as Bitmap's background colour (`#RRGGBB`): white unless `<MatteColor>` says.
    pub fn matte(&self) -> String {
        self.matte_color
            .as_ref()
            .and_then(|m| m.attr("color"))
            .map_or_else(|| "#FFFFFF".to_owned(), str::to_owned)
    }

    /// A component's instance (`DOMComponentInstance`: its parameters and data bindings
    /// kept as XML).
    pub fn is_component(&self) -> bool {
        self.meta.element_name() == Some("DOMComponentInstance")
    }

    /// A compiled clip's instance (`DOMCompiledClipInstance`: an AS2 v2 component placed from
    /// its SWC; its library item is a `DOMCompiledClipItem`, with no timeline).
    pub fn is_compiled_clip(&self) -> bool {
        self.meta.element_name() == Some("DOMCompiledClipInstance")
    }
}

impl XmlNode for SymbolInstance {
    fn accepts(name: &str) -> bool {
        matches!(
            name,
            "DOMSymbolInstance" | "DOMComponentInstance" | "DOMCompiledClipInstance"
        )
    }
    fn from_xml(e: &Element) -> Self {
        let mut s = Self::default();
        let mut r = R::new(e);
        s.read_attrs(&mut r);
        s.matrix = opt_wrapped(&mut r, "matrix");
        s.transformation_point = opt_wrapped(&mut r, "transformationPoint");
        s.color = opt_wrapped(&mut r, "color");
        s.matte_color = r.child("MatteColor").cloned();
        s.filters = opt_list(&mut r, "filters");
        s.actionscript = r.child("Actionscript").cloned();
        (s.meta, s.extra) = r.finish();
        s
    }
    fn to_xml(&self) -> Element {
        let tag = if self.is_component() {
            "DOMComponentInstance"
        } else if self.is_compiled_clip() {
            "DOMCompiledClipInstance"
        } else {
            "DOMSymbolInstance"
        };
        let mut w = W::new(tag, &self.meta);
        self.write_attrs(&mut w);
        if let Some(m) = &self.matrix {
            w.child(m.write());
        }
        if let Some(p) = &self.transformation_point {
            w.child(p.write());
        }
        if let Some(c) = &self.color {
            w.child(c.write());
        }
        if let Some(m) = &self.matte_color {
            w.child(m.clone());
        }
        if let Some(f) = &self.filters {
            w.child(f.write());
        }
        if let Some(a) = &self.actionscript {
            w.child(a.clone());
        }
        w.finish(&self.extra)
    }
}

impl SymbolInstance {
    /// Sets (or with `None` or "" removes) the instance's script, stored as legacy 5.5 stores it
    /// (after the transformation point).
    pub fn set_script(&mut self, text: Option<&str>) {
        self.actionscript = crate::timeline::script_element(text);
    }

    /// The instance's script (`on (…)` / `onClipEvent (…)` handlers).
    pub fn script(&self) -> Option<String> {
        self.actionscript
            .as_ref()
            .map(|a| a.child("script").map(Element::text).unwrap_or_default())
    }
}

attrs! {
    /// `<DOMBitmapInstance>`.
    pub struct BitmapInstance {
        locked: bool = "locked",
        library_item_name: String = "libraryItemName",
        name: String = "name",
        reference_id: String = "referenceID",
        selected: bool = "selected",
    }
    children {
        matrix: Option<Wrapped<Matrix>>,
        transformation_point: Option<Wrapped<Point>>,
    }
}

impl XmlNode for BitmapInstance {
    fn accepts(name: &str) -> bool {
        name == "DOMBitmapInstance"
    }
    fn from_xml(e: &Element) -> Self {
        let mut s = Self::default();
        let mut r = R::new(e);
        s.read_attrs(&mut r);
        s.matrix = opt_wrapped(&mut r, "matrix");
        s.transformation_point = opt_wrapped(&mut r, "transformationPoint");
        (s.meta, s.extra) = r.finish();
        s
    }
    fn to_xml(&self) -> Element {
        let mut w = W::new("DOMBitmapInstance", &self.meta);
        self.write_attrs(&mut w);
        if let Some(m) = &self.matrix {
            w.child(m.write());
        }
        if let Some(p) = &self.transformation_point {
            w.child(p.write());
        }
        w.finish(&self.extra)
    }
}

attrs! {
    /// `<DOMVideoInstance>`: a placed video item. The frame is the video's box in twips (0 to 3200
    /// × 2400 for a video object for ActionScript).
    pub struct VideoInstance {
        library_item_name: String = "libraryItemName",
        name: String = "name",
        reference_id: String = "referenceID",
        selected: bool = "selected",
        frame_left: f64 = "frameLeft",
        frame_top: f64 = "frameTop",
        frame_right: f64 = "frameRight",
        frame_bottom: f64 = "frameBottom",
    }
    children {
        matrix: Option<Wrapped<Matrix>>,
        transformation_point: Option<Wrapped<Point>>,
    }
}

impl VideoInstance {
    /// The video's box in its own coordinates, in pixels: (left, top, right, bottom).
    pub fn frame(&self) -> (f64, f64, f64, f64) {
        (
            self.frame_left.unwrap_or(0.0) / 20.0,
            self.frame_top.unwrap_or(0.0) / 20.0,
            self.frame_right.unwrap_or(0.0) / 20.0,
            self.frame_bottom.unwrap_or(0.0) / 20.0,
        )
    }
}

impl XmlNode for VideoInstance {
    fn accepts(name: &str) -> bool {
        name == "DOMVideoInstance"
    }
    fn from_xml(e: &Element) -> Self {
        let mut s = Self::default();
        let mut r = R::new(e);
        s.read_attrs(&mut r);
        s.matrix = opt_wrapped(&mut r, "matrix");
        s.transformation_point = opt_wrapped(&mut r, "transformationPoint");
        (s.meta, s.extra) = r.finish();
        s
    }
    fn to_xml(&self) -> Element {
        let mut w = W::new("DOMVideoInstance", &self.meta);
        self.write_attrs(&mut w);
        if let Some(m) = &self.matrix {
            w.child(m.write());
        }
        if let Some(p) = &self.transformation_point {
            w.child(p.write());
        }
        w.finish(&self.extra)
    }
}

attrs! {
    /// `<DOMGroup>`.
    pub struct Group {
        locked: bool = "locked",
        selected: bool = "selected",
    }
    children {
        matrix: Option<Wrapped<Matrix>>,
        transformation_point: Option<Wrapped<Point>>,
        members: Option<List<PageElement>>,
    }
}

impl XmlNode for Group {
    fn accepts(name: &str) -> bool {
        name == "DOMGroup"
    }
    fn from_xml(e: &Element) -> Self {
        let mut s = Self::default();
        let mut r = R::new(e);
        s.read_attrs(&mut r);
        s.matrix = opt_wrapped(&mut r, "matrix");
        s.transformation_point = opt_wrapped(&mut r, "transformationPoint");
        s.members = opt_list(&mut r, "members");
        (s.meta, s.extra) = r.finish();
        s
    }
    fn to_xml(&self) -> Element {
        let mut w = W::new("DOMGroup", &self.meta);
        self.write_attrs(&mut w);
        if let Some(m) = &self.matrix {
            w.child(m.write());
        }
        if let Some(p) = &self.transformation_point {
            w.child(p.write());
        }
        if let Some(m) = &self.members {
            w.child(m.write());
        }
        w.finish(&self.extra)
    }
}

attrs! {
    /// `<DOMTextAttrs>`: character and paragraph formatting of a text run.
    pub struct TextAttrs {
        // Legacy 5.5's order (the corpus's text): new attributes land where legacy 5.5 writes them.
        alignment: String = "alignment",
        alias_text: bool = "aliasText",
        auto_kern: bool = "autoKern",
        bold: bool = "bold",
        italic: bool = "italic",
        rotation: bool = "rotation",
        indent: f64 = "indent",
        left_margin: f64 = "leftMargin",
        letter_spacing: f64 = "letterSpacing",
        line_spacing: f64 = "lineSpacing",
        right_margin: f64 = "rightMargin",
        use_screen_spacing: bool = "useScreenSpacing",
        size: f64 = "size",
        bitmap_size: f64 = "bitmapSize",
        face: String = "face",
        fill_color: String = "fillColor",
        alpha: f64 = "alpha",
        line_height: f64 = "lineHeight",
        character_position: String = "characterPosition",
        url: String = "url",
        target: String = "target",
    }
}
crate::geom::leaf_node!(TextAttrs, "DOMTextAttrs");

attrs! {
    /// `<DOMTextRun>`: characters with one set of attributes.
    pub struct TextRun {}
    children {
        characters: Option<TextValue>,
        text_attrs: Option<Wrapped<TextAttrs>>,
    }
}

impl XmlNode for TextRun {
    fn accepts(name: &str) -> bool {
        name == "DOMTextRun"
    }
    fn from_xml(e: &Element) -> Self {
        let mut s = Self::default();
        let mut r = R::new(e);
        s.characters = r.child("characters").map(TextValue::from_xml);
        s.text_attrs = opt_wrapped(&mut r, "textAttrs");
        (s.meta, s.extra) = r.finish();
        s
    }
    fn to_xml(&self) -> Element {
        let mut w = W::new("DOMTextRun", &self.meta);
        if let Some(c) = &self.characters {
            w.child(c.to_xml());
        }
        if let Some(t) = &self.text_attrs {
            w.child(t.write());
        }
        w.finish(&self.extra)
    }
}

attrs! {
    /// `<DOMStaticText>`, `<DOMDynamicText>` or `<DOMInputText>` (`kind`).
    pub struct Text {
        // Legacy 5.5's order (the corpus's text): new attributes land where legacy 5.5 writes them.
        locked: bool = "locked",
        name: String = "name",
        selected: bool = "selected",
        // The Strings panel's ID (dynamic and input text).
        localization_string_id: String = "localizationStringID",
        font_rendering_mode: String = "fontRenderingMode",
        // Vertical text's box top (`top` before `left`).
        top: f64 = "top",
        left: f64 = "left",
        width: f64 = "width",
        height: f64 = "height",
        // Custom anti-alias (fontRenderingMode "customThicknessSharpness").
        anti_alias_sharpness: f64 = "antiAliasSharpness",
        anti_alias_thickness: f64 = "antiAliasThickness",
        auto_expand: bool = "autoExpand",
        // Accessibility of input and dynamic text, after autoExpand (tabIndex and silent placed as
        // an instance has them).
        acc_name: String = "accName",
        description: String = "description",
        shortcut: String = "shortcut",
        tab_index: u32 = "tabIndex",
        silent: bool = "silent",
        has_accessible_data: bool = "hasAccessibleData",
        include_outlines: bool = "includeOutlines",
        is_selectable: bool = "isSelectable",
        scrollable: bool = "scrollable",
        border: bool = "border",
        render_as_html: bool = "renderAsHTML",
        variable_name: String = "variableName",
        line_type: String = "lineType",
        max_characters: u32 = "maxCharacters",
        orientation: String = "orientation",
    }
    children {
        kind: String,
        matrix: Option<Wrapped<Matrix>>,
        /// Set for a motion tween's target.
        transformation_point: Option<Wrapped<Point>>,
        text_runs: Option<List<TextRun>>,
        filters: Option<List<Filter>>,
    }
}

impl XmlNode for Text {
    fn accepts(name: &str) -> bool {
        matches!(name, "DOMStaticText" | "DOMDynamicText" | "DOMInputText")
    }
    fn from_xml(e: &Element) -> Self {
        let mut s = Self {
            kind: e.name.clone(),
            ..Default::default()
        };
        let mut r = R::new(e);
        s.read_attrs(&mut r);
        s.matrix = opt_wrapped(&mut r, "matrix");
        s.transformation_point = opt_wrapped(&mut r, "transformationPoint");
        s.text_runs = opt_list(&mut r, "textRuns");
        s.filters = opt_list(&mut r, "filters");
        (s.meta, s.extra) = r.finish();
        s
    }
    fn to_xml(&self) -> Element {
        let mut w = W::new(&self.kind, &self.meta);
        self.write_attrs(&mut w);
        if let Some(m) = &self.matrix {
            w.child(m.write());
        }
        if let Some(p) = &self.transformation_point {
            w.child(p.write());
        }
        if let Some(t) = &self.text_runs {
            w.child(t.write());
        }
        if let Some(f) = &self.filters {
            w.child(f.write());
        }
        w.finish(&self.extra)
    }
}

impl Text {
    /// All characters of all runs.
    pub fn plain_text(&self) -> String {
        self.text_runs
            .iter()
            .flat_map(List::iter)
            .filter_map(|r| r.characters.as_ref())
            .map(|c| c.text.as_str())
            .collect()
    }
}

attrs! {
    /// `<DOMRectangleObject>` or `<DOMOvalObject>` (`kind`): a primitive shape.
    pub struct Primitive {
        // In the order legacy 5.5 writes them.
        object_width: f64 = "objectWidth",
        object_height: f64 = "objectHeight",
        x: f64 = "x",
        y: f64 = "y",
        // Arrange ▸ Lock, before the corner lock.
        locked: bool = "locked",
        selected: bool = "selected",
        lock_flag: bool = "lockFlag",
        close_path: bool = "closePath",
        start_angle: f64 = "startAngle",
        inner_radius: f64 = "innerRadius",
        end_angle: f64 = "endAngle",
        top_left_radius: f64 = "topLeftRadius",
        top_right_radius: f64 = "topRightRadius",
        bottom_left_radius: f64 = "bottomLeftRadius",
        bottom_right_radius: f64 = "bottomRightRadius",
    }
    children {
        kind: String,
        matrix: Option<Wrapped<Matrix>>,
        transformation_point: Option<Wrapped<Point>>,
        fill: Option<Wrapped<crate::style::Fill>>,
        stroke: Option<Wrapped<crate::style::Stroke>>,
    }
}

impl XmlNode for Primitive {
    fn accepts(name: &str) -> bool {
        matches!(name, "DOMRectangleObject" | "DOMOvalObject")
    }
    fn from_xml(e: &Element) -> Self {
        let mut s = Self {
            kind: e.name.clone(),
            ..Default::default()
        };
        let mut r = R::new(e);
        s.read_attrs(&mut r);
        s.matrix = opt_wrapped(&mut r, "matrix");
        s.transformation_point = opt_wrapped(&mut r, "transformationPoint");
        s.fill = opt_wrapped(&mut r, "fill");
        s.stroke = opt_wrapped(&mut r, "stroke");
        (s.meta, s.extra) = r.finish();
        s
    }
    fn to_xml(&self) -> Element {
        let mut w = W::new(&self.kind, &self.meta);
        self.write_attrs(&mut w);
        if let Some(m) = &self.matrix {
            w.child(m.write());
        }
        if let Some(p) = &self.transformation_point {
            w.child(p.write());
        }
        if let Some(f) = &self.fill {
            w.child(f.write());
        }
        if let Some(st) = &self.stroke {
            w.child(st.write());
        }
        w.finish(&self.extra)
    }
}

/// An element on a frame, in a group or in a symbol.
#[derive(Debug, Clone, PartialEq)]
// Instances are the largest by far; boxing them would touch every match on elements.
#[allow(clippy::large_enum_variant)]
pub enum PageElement {
    Shape(Shape),
    SymbolInstance(SymbolInstance),
    BitmapInstance(BitmapInstance),
    Video(VideoInstance),
    Group(Group),
    Text(Text),
    Primitive(Primitive),
}

impl PageElement {
    /// Modify ▸ Arrange ▸ Lock: locked elements can't be selected on the stage.
    pub fn is_locked(&self) -> bool {
        let l = match self {
            PageElement::Shape(s) => s.locked,
            PageElement::SymbolInstance(i) => i.locked,
            PageElement::BitmapInstance(b) => b.locked,
            PageElement::Group(g) => g.locked,
            PageElement::Text(t) => t.locked,
            PageElement::Primitive(p) => p.locked,
            PageElement::Video(_) => None,
        };
        l == Some(true)
    }

    /// Locks or unlocks it (`None` clears the attribute), a group's members with it (legacy 5.5
    /// writes `locked` on them too).
    pub fn set_locked(&mut self, v: Option<bool>) {
        match self {
            PageElement::Shape(s) => s.locked = v,
            PageElement::SymbolInstance(i) => i.locked = v,
            PageElement::BitmapInstance(b) => b.locked = v,
            PageElement::Group(g) => {
                g.locked = v;
                for it in g.members.iter_mut().flat_map(|l| l.items.iter_mut()) {
                    if let crate::Item::Typed(m) = it {
                        m.set_locked(v);
                    }
                }
            }
            PageElement::Text(t) => t.locked = v,
            PageElement::Primitive(p) => p.locked = v,
            PageElement::Video(_) => {}
        }
    }
}

impl XmlNode for PageElement {
    fn accepts(name: &str) -> bool {
        Shape::accepts(name)
            || SymbolInstance::accepts(name)
            || BitmapInstance::accepts(name)
            || VideoInstance::accepts(name)
            || Group::accepts(name)
            || Text::accepts(name)
            || Primitive::accepts(name)
    }
    fn from_xml(e: &Element) -> Self {
        match e.name.as_str() {
            "DOMShape" => PageElement::Shape(Shape::from_xml(e)),
            "DOMSymbolInstance" | "DOMComponentInstance" | "DOMCompiledClipInstance" => {
                PageElement::SymbolInstance(SymbolInstance::from_xml(e))
            }
            "DOMBitmapInstance" => PageElement::BitmapInstance(BitmapInstance::from_xml(e)),
            "DOMVideoInstance" => PageElement::Video(VideoInstance::from_xml(e)),
            "DOMGroup" => PageElement::Group(Group::from_xml(e)),
            "DOMRectangleObject" | "DOMOvalObject" => {
                PageElement::Primitive(Primitive::from_xml(e))
            }
            _ => PageElement::Text(Text::from_xml(e)),
        }
    }
    fn to_xml(&self) -> Element {
        match self {
            PageElement::Shape(x) => x.to_xml(),
            PageElement::SymbolInstance(x) => x.to_xml(),
            PageElement::BitmapInstance(x) => x.to_xml(),
            PageElement::Video(x) => x.to_xml(),
            PageElement::Group(x) => x.to_xml(),
            PageElement::Text(x) => x.to_xml(),
            PageElement::Primitive(x) => x.to_xml(),
        }
    }
}
