//! SplashCraft's icons: vector drawings on a 16 × 16 grid in legacy 5.5's visual language (dark
//! ink, light grey bodies, a little shading), painted at any size so they stay sharp on HiDPI
//! screens and in the web build. Drawn by us (PLAN §2, principle 5; step M6i): no bitmaps from
//! legacy 5.5 and no third-party icon set.
//!
//! Filled pieces are convex (egui fills convex polygons); a non-convex outline is filled
//! piece by piece and stroked as one closed path.

use egui::epaint::{Mesh, PathShape, PathStroke};
use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, pos2};

/// Every icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Icon {
    Selection,
    Subselection,
    FreeTransform,
    GradientTransform,
    Rotation3D,
    Translation3D,
    Lasso,
    Pen,
    AddAnchor,
    DeleteAnchor,
    ConvertAnchor,
    Text,
    Line,
    Rectangle,
    Oval,
    RectanglePrimitive,
    OvalPrimitive,
    PolyStar,
    Pencil,
    Brush,
    SprayBrush,
    Deco,
    Bone,
    Bind,
    PaintBucket,
    InkBottle,
    Eyedropper,
    Eraser,
    Hand,
    Zoom,
    // Tool options and the colour section.
    /// The Zoom tool's Enlarge and Reduce options.
    ZoomEnlarge,
    ZoomReduce,
    ObjectDrawing,
    /// Snap to Objects (the Selection, Line, Pen and shape tools' option).
    Snap,
    Straighten,
    Smooth,
    Ink,
    Distort,
    Faucet,
    /// The Paint Bucket's and Brush's Lock Fill modifier.
    LockFill,
    /// The Paint Bucket's Gap Size: a ring whose opening grows with the gaps closed.
    GapNone,
    GapSmall,
    GapMedium,
    GapLarge,
    /// The Lasso's Polygon Mode modifier.
    LassoPolygon,
    /// The Lasso's Magic Wand modifier, and its Settings button.
    MagicWand,
    MagicWandSettings,
    /// Free Transform's Envelope modifier.
    Envelope,
    /// Free Transform's Rotate and Skew modifier.
    RotateSkew,
    /// Free Transform's Scale modifier.
    ScaleOnly,
    StrokeColor,
    FillColor,
    BlackWhite,
    SwapColors,
    // The Align panel.
    AlignLeft,
    AlignHCenter,
    AlignRight,
    AlignTop,
    AlignVCenter,
    AlignBottom,
    DistributeTop,
    DistributeVCenter,
    DistributeBottom,
    DistributeLeft,
    DistributeHCenter,
    DistributeRight,
    MatchWidth,
    MatchHeight,
    MatchBoth,
    SpaceVertical,
    SpaceHorizontal,
    // The Transform and Info panels.
    ScaleWidth,
    ScaleHeight,
    ConstrainOn,
    ConstrainOff,
    ResetScale,
    Rotate,
    SkewH,
    SkewV,
    DuplicateTransform,
    RemoveTransform,
    RegistrationCorner,
    RegistrationCenter,
    Crosshair,
    // The Timeline.
    NewLayer,
    NewFolder,
    Trash,
    Rewind,
    StepBack,
    Play,
    Pause,
    StepForward,
    GoToEnd,
    CenterFrame,
    Loop,
    OnionSkin,
    OnionOutlines,
    EditMultiple,
    OnionMarkers,
    Eye,
    Padlock,
    Hidden,
    OutlineBox,
    // The Library.
    NewSymbol,
    Properties,
    LibMovieClip,
    LibGraphic,
    LibButton,
    LibBitmap,
    LibSound,
    LibVideo,
    LibFont,
    LibFolder,
    /// Properties' header for a raw shape: a square overlapped by a circle (legacy 5.5's).
    KindShape,
    /// Properties' header for several kinds of thing: four small shapes in a grid.
    KindMixed,
    /// Properties' header for frames: a strip of frame cells under a playhead.
    KindFrame,
    // The panel dock (collapsed panels), `PANEL_TABS` order.
    PanelProperties,
    PanelLibrary,
    PanelHistory,
    PanelColor,
    PanelSwatches,
    PanelAlign,
    PanelInfo,
    PanelTransform,
    PanelScene,
    PanelAccessibility,
    PanelMovieExplorer,
    PanelComponents,
    PanelComponentInspector,
    PanelCodeSnippets,
    PanelStrings,
    PanelMotionPresets,
    PanelActions,
    // The Actions panel's toolbar.
    ActAdd,
    ActFind,
    ActTarget,
    ActCheck,
    ActFormat,
    ActHint,
    ActDebug,
    ActCollapseBraces,
    ActCollapseSelection,
    ActExpandAll,
    ActBlockComment,
    ActLineComment,
    ActRemoveComment,
    ActToolbox,
    // Properties (text and filters) and the Motion Editor.
    TextAlignLeft,
    TextAlignCenter,
    TextAlignRight,
    TextJustify,
    TextIndent,
    LineSpacing,
    MarginLeft,
    MarginRight,
    TextSelectable,
    TextHtml,
    TextBorder,
    FilterPresets,
    Clipboard,
    KeyPrev,
    KeyNext,
    KeyAdd,
    KeyRemove,
    Minus,
    Plus,
    /// The Component Inspector's Add field: a plus under a dotted bracket (a field under the
    /// selected one).
    AddNested,
    /// Properties ▸ TWEENING: a broken tween's warning (a yellow triangle with "!").
    TweenWarning,
    // Dialogs and panel menus.
    PanelMenu,
    Close,
    NoColor,
    /// The colour swatch pop-up's colour picker button: a colour wheel.
    ColorWheel,
    GradientSwatch,
    Settings,
    Wrench,
    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    FolderUp,
    Document,
    /// A SWC (Library path entries).
    Swc,
    /// Properties ▸ CUE POINTS: Import (a folder) and Export (a disk).
    CueImport,
    CueExport,
    // The Project panel.
    PanelProject,
    ProjNewFile,
    ProjNewClass,
    ProjPin,
    /// An FLA in the tree (`ProjDefaultFla`: the default document, with a star).
    ProjFla,
    ProjDefaultFla,
}

const INK: Color32 = Color32::from_rgb(0x1d, 0x1d, 0x1d);
const DARK: Color32 = Color32::from_rgb(0x55, 0x55, 0x55);
const MID: Color32 = Color32::from_rgb(0x9a, 0x9a, 0x9a);
const SOFT: Color32 = Color32::from_rgb(0xc8, 0xc8, 0xc8);
const LIGHT: Color32 = Color32::from_rgb(0xf4, 0xf4, 0xf4);
/// Library symbols' blue, a hidden layer's red, folders' tan, a bitmap's green and sun.
const BLUE: Color32 = Color32::from_rgb(0x2f, 0x6c, 0xb5);
const PALE_BLUE: Color32 = Color32::from_rgb(0x8f, 0xb6, 0xe3);
const RED: Color32 = Color32::from_rgb(0xd0, 0x1e, 0x1e);
const TAN: Color32 = Color32::from_rgb(0xe8, 0xd3, 0x8e);
const GREEN: Color32 = Color32::from_rgb(0x4a, 0x9a, 0x3c);
const SUN: Color32 = Color32::from_rgb(0xf2, 0xc2, 0x2e);

/// Paints `icon` centred in `rect`, as large as fits; `enabled: false` greys it out.
pub fn paint(painter: &Painter, rect: Rect, icon: Icon, enabled: bool) {
    let side = rect.width().min(rect.height());
    let s = side / 16.0;
    let o = rect.center() - egui::vec2(8.0 * s, 8.0 * s);
    let g = G {
        painter,
        o,
        s,
        alpha: if enabled { 1.0 } else { 0.35 },
    };
    g.icon(icon);
}

/// A drawing context: grid units → screen.
struct G<'a> {
    painter: &'a Painter,
    o: Pos2,
    s: f32,
    alpha: f32,
}

type P = (f32, f32);

impl G<'_> {
    fn pt(&self, (x, y): P) -> Pos2 {
        pos2(self.o.x + x * self.s, self.o.y + y * self.s)
    }

    fn c(&self, c: Color32) -> Color32 {
        let c = crate::theme::adapt(c);
        if self.alpha >= 1.0 {
            c
        } else {
            c.gamma_multiply(self.alpha)
        }
    }

    fn stroke(&self, w: f32, c: Color32) -> Stroke {
        Stroke::new((w * self.s).max(0.6), self.c(c))
    }

    /// A convex polygon, filled and optionally outlined.
    fn poly(&self, pts: &[P], fill: Color32, line: Option<(f32, Color32)>) {
        let pts: Vec<Pos2> = pts.iter().map(|&p| self.pt(p)).collect();
        let stroke = line.map_or(PathStroke::NONE, |(w, c)| self.stroke(w, c).into());
        self.painter
            .add(PathShape::convex_polygon(pts, self.c(fill), stroke));
    }

    /// An open or closed outline.
    fn path(&self, pts: &[P], closed: bool, w: f32, c: Color32) {
        let pts: Vec<Pos2> = pts.iter().map(|&p| self.pt(p)).collect();
        let stroke = self.stroke(w, c);
        self.painter.add(if closed {
            PathShape::closed_line(pts, stroke)
        } else {
            PathShape::line(pts, stroke)
        });
    }

    fn line(&self, a: P, b: P, w: f32, c: Color32) {
        self.painter
            .line_segment([self.pt(a), self.pt(b)], self.stroke(w, c));
    }

    fn circle(&self, c: P, r: f32, fill: Color32, line: Option<(f32, Color32)>) {
        let stroke = line.map_or(Stroke::NONE, |(w, col)| self.stroke(w, col));
        self.painter
            .circle(self.pt(c), r * self.s, self.c(fill), stroke);
    }

    /// Two blue arrows pointing at each other (the collapse tools).
    fn inward_arrows(&self) {
        self.line((1.0, 4.0), (6.0, 4.0), 1.2, BLUE);
        self.line((10.0, 4.0), (15.0, 4.0), 1.2, BLUE);
        self.poly(&[(7.5, 4.0), (4.5, 2.0), (4.5, 6.0)], BLUE, None);
        self.poly(&[(8.5, 4.0), (11.5, 2.0), (11.5, 6.0)], BLUE, None);
    }

    /// A blue speech bubble (the comment tools).
    fn bubble(&self) {
        self.rect((2.0, 2.5), (13.0, 10.5), BLUE, Some((0.8, INK)));
        self.poly(
            &[(4.5, 10.5), (8.0, 10.5), (4.0, 14.5)],
            BLUE,
            Some((0.8, INK)),
        );
        self.rect((2.4, 2.9), (12.6, 10.1), BLUE, None);
    }

    /// A small "A" (the Find tool's lens).
    fn text_glyph_a(&self) {
        self.path(&[(4.6, 9.0), (6.5, 3.8), (8.4, 9.0)], false, 1.0, BLUE);
        self.line((5.3, 7.2), (7.7, 7.2), 0.9, BLUE);
    }

    fn rect(&self, a: P, b: P, fill: Color32, line: Option<(f32, Color32)>) {
        self.poly(&[a, (b.0, a.1), b, (a.0, b.1)], fill, line);
    }

    /// A rectangle shaded from `c0` (top left) to `c1` (bottom right).
    fn shaded(&self, a: P, b: P, c0: Color32, c1: Color32) {
        let mut m = Mesh::default();
        let mid = lerp(c0, c1, 0.5);
        for (p, col) in [(a, c0), ((b.0, a.1), mid), (b, c1), ((a.0, b.1), mid)] {
            m.colored_vertex(self.pt(p), self.c(col));
        }
        m.add_triangle(0, 1, 2);
        m.add_triangle(0, 2, 3);
        self.painter.add(Shape::mesh(m));
    }

    /// A rectangle shaded left to right.
    fn ramp(&self, a: P, b: P, c0: Color32, c1: Color32) {
        let mut m = Mesh::default();
        for (p, col) in [(a, c0), ((b.0, a.1), c1), (b, c1), ((a.0, b.1), c0)] {
            m.colored_vertex(self.pt(p), self.c(col));
        }
        m.add_triangle(0, 1, 2);
        m.add_triangle(0, 2, 3);
        self.painter.add(Shape::mesh(m));
    }

    /// A bar from `a` to `b`, `w` wide (convex).
    fn stick(&self, a: P, b: P, w: f32, fill: Color32, line: Option<(f32, Color32)>) {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let len = (dx * dx + dy * dy).sqrt().max(1e-3);
        let (nx, ny) = (-dy / len * w / 2.0, dx / len * w / 2.0);
        self.poly(
            &[
                (a.0 + nx, a.1 + ny),
                (b.0 + nx, b.1 + ny),
                (b.0 - nx, b.1 - ny),
                (a.0 - nx, a.1 - ny),
            ],
            fill,
            line,
        );
    }

    fn icon(&self, icon: Icon) {
        use Icon::*;
        match icon {
            Selection => self.arrow(0.0, 0.0, 1.0, INK, INK),
            Subselection => self.arrow(0.0, 0.0, 1.0, LIGHT, INK),
            FreeTransform => {
                self.dashed_box((5.5, 4.0), (14.5, 13.0));
                self.arrow(-2.5, -0.5, 0.75, INK, INK);
            }
            GradientTransform => {
                self.ramp((2.0, 3.0), (12.0, 13.0), LIGHT, DARK);
                self.rect(
                    (2.0, 3.0),
                    (12.0, 13.0),
                    Color32::TRANSPARENT,
                    Some((1.0, INK)),
                );
                self.line((12.0, 8.0), (14.5, 8.0), 0.9, INK);
                self.circle((14.5, 8.0), 1.3, LIGHT, Some((0.9, INK)));
                self.rect((10.8, 1.8), (13.2, 4.2), LIGHT, Some((0.9, INK)));
            }
            Rotation3D => {
                self.circle((8.0, 8.0), 5.5, SOFT, Some((1.0, INK)));
                self.circle((6.5, 6.3), 2.2, LIGHT, None);
                self.path(&ellipse(8.0, 8.5, 7.3, 2.6, 24), true, 1.1, INK);
            }
            Translation3D => {
                let o = (6.0, 10.0);
                self.line(o, (6.0, 2.0), 1.2, INK);
                self.line(o, (14.0, 10.0), 1.2, INK);
                self.line(o, (2.0, 14.0), 1.2, INK);
                self.poly(&[(6.0, 1.0), (4.5, 3.5), (7.5, 3.5)], INK, None);
                self.poly(&[(15.0, 10.0), (12.5, 8.5), (12.5, 11.5)], INK, None);
                self.poly(&[(1.3, 14.7), (2.0, 12.0), (4.0, 13.8)], INK, None);
            }
            Lasso => {
                self.path(&ellipse(9.0, 6.0, 5.5, 3.6, 28), true, 1.2, INK);
                self.path(
                    &[
                        (5.0, 8.4),
                        (4.2, 10.0),
                        (5.5, 11.2),
                        (4.4, 12.6),
                        (2.5, 14.5),
                    ],
                    false,
                    1.1,
                    INK,
                );
            }
            Pen => self.pen(0.0, 0.0, 1.0),
            AddAnchor => {
                self.pen(-1.8, 0.0, 0.85);
                self.line((10.5, 12.5), (15.0, 12.5), 1.3, INK);
                self.line((12.75, 10.25), (12.75, 14.75), 1.3, INK);
            }
            DeleteAnchor => {
                self.pen(-1.8, 0.0, 0.85);
                self.line((10.5, 12.5), (15.0, 12.5), 1.3, INK);
            }
            ConvertAnchor => {
                self.path(&[(2.5, 13.5), (8.0, 3.5), (13.5, 13.5)], false, 1.4, INK);
                self.rect((6.8, 2.3), (9.2, 4.7), LIGHT, Some((0.9, INK)));
            }
            Text => {
                self.rect((2.0, 2.0), (14.0, 4.0), INK, None);
                self.rect((2.0, 2.0), (3.0, 5.8), INK, None);
                self.rect((13.0, 2.0), (14.0, 5.8), INK, None);
                self.rect((7.0, 3.5), (9.0, 13.5), INK, None);
                self.rect((5.0, 13.0), (11.0, 14.5), INK, None);
            }
            Line => self.line((2.5, 2.5), (13.5, 13.5), 1.5, INK),
            Rectangle => {
                self.shaded((2.0, 3.0), (14.0, 13.0), LIGHT, MID);
                self.rect(
                    (2.0, 3.0),
                    (14.0, 13.0),
                    Color32::TRANSPARENT,
                    Some((1.2, INK)),
                );
            }
            Oval => self.oval(),
            RectanglePrimitive => {
                self.shaded((2.0, 3.0), (14.0, 13.0), LIGHT, MID);
                self.rect(
                    (2.0, 3.0),
                    (14.0, 13.0),
                    Color32::TRANSPARENT,
                    Some((1.2, INK)),
                );
                for p in [(4.0, 5.0), (12.0, 5.0), (4.0, 11.0), (12.0, 11.0)] {
                    self.circle(p, 0.9, INK, None);
                }
            }
            OvalPrimitive => {
                self.oval();
                for p in [(8.0, 3.8), (8.0, 12.2), (3.0, 8.0), (13.0, 8.0)] {
                    self.circle(p, 0.9, INK, None);
                }
            }
            PolyStar => {
                let hex: Vec<P> = (0..6)
                    .map(|k| {
                        let a = std::f32::consts::FRAC_PI_3 * k as f32;
                        (8.0 + 6.0 * a.cos(), 8.0 + 6.0 * a.sin())
                    })
                    .collect();
                self.poly(&hex, SOFT, Some((1.2, INK)));
                self.poly(
                    &hex[3..]
                        .iter()
                        .chain(&hex[..1])
                        .copied()
                        .collect::<Vec<_>>(),
                    LIGHT,
                    None,
                );
                self.path(&hex, true, 1.2, INK);
            }
            Pencil => self.pencil(0.0, 0.0, 1.0),
            Brush => self.brush(0.0, 0.0, 1.0),
            SprayBrush => {
                self.rect((8.0, 6.0), (13.0, 14.5), SOFT, Some((1.0, INK)));
                self.rect((9.5, 3.5), (11.5, 6.0), MID, Some((0.9, INK)));
                for p in [
                    (6.0, 3.0),
                    (4.0, 5.0),
                    (6.0, 6.5),
                    (2.5, 3.0),
                    (3.5, 8.0),
                    (2.0, 6.0),
                ] {
                    self.circle(p, 0.75, INK, None);
                }
            }
            Deco => {
                for (k, p) in [(2.5, 9.0), (3.5, 6.0), (6.0, 4.0), (2.0, 12.5), (5.0, 8.0)]
                    .into_iter()
                    .enumerate()
                {
                    self.circle(p, if k % 2 == 0 { 1.1 } else { 0.8 }, INK, None);
                }
                self.pencil(3.0, -1.0, 0.75);
            }
            Bone => self.bone(),
            Bind => {
                self.bone();
                self.circle((12.5, 12.5), 2.2, LIGHT, Some((1.0, INK)));
                self.circle((12.5, 12.5), 0.8, INK, None);
            }
            PaintBucket => self.bucket(0.0, 0.0, 1.0),
            InkBottle => {
                self.rect((4.0, 8.0), (12.0, 14.5), INK, None);
                self.poly(
                    &[(4.0, 8.0), (12.0, 8.0), (10.0, 6.0), (6.0, 6.0)],
                    INK,
                    None,
                );
                self.rect((6.5, 3.5), (9.5, 6.2), DARK, Some((0.8, INK)));
                self.rect((6.0, 1.5), (10.0, 3.6), MID, Some((0.8, INK)));
                self.rect((5.3, 9.2), (6.6, 13.2), MID, None);
            }
            Eyedropper => {
                self.stick((11.0, 5.0), (4.5, 11.5), 2.6, LIGHT, Some((1.0, INK)));
                self.stick((11.6, 4.4), (13.0, 3.0), 3.4, INK, None);
                self.circle((13.2, 2.8), 2.0, INK, None);
                self.line((4.5, 11.5), (2.0, 14.0), 1.2, INK);
                self.stick((9.5, 6.5), (6.0, 10.0), 1.0, DARK, None);
            }
            Eraser => {
                self.poly(
                    &[(2.0, 9.0), (8.0, 3.5), (14.0, 7.0), (8.5, 12.5)],
                    LIGHT,
                    Some((1.0, INK)),
                );
                self.poly(
                    &[(2.0, 9.0), (8.5, 12.5), (8.5, 14.5), (2.0, 11.0)],
                    SOFT,
                    Some((1.0, INK)),
                );
                self.poly(
                    &[(8.5, 12.5), (14.0, 7.0), (14.0, 9.0), (8.5, 14.5)],
                    MID,
                    Some((1.0, INK)),
                );
            }
            Hand => self.hand(),
            Zoom => {
                self.stick((9.8, 9.8), (14.0, 14.0), 2.6, INK, None);
                self.circle((6.5, 6.5), 4.8, LIGHT, Some((1.4, INK)));
                self.circle((5.3, 5.3), 1.4, Color32::WHITE, None);
            }
            ZoomEnlarge | ZoomReduce => {
                self.stick((9.8, 9.8), (14.0, 14.0), 2.6, INK, None);
                self.circle((6.5, 6.5), 4.8, LIGHT, Some((1.4, INK)));
                self.path(&[(4.2, 6.5), (8.8, 6.5)], false, 1.4, INK);
                if matches!(icon, ZoomEnlarge) {
                    self.path(&[(6.5, 4.2), (6.5, 8.8)], false, 1.4, INK);
                }
            }
            ObjectDrawing => {
                self.rect((2.0, 2.0), (14.0, 14.0), LIGHT, Some((1.0, INK)));
                self.circle((8.0, 8.0), 3.8, MID, Some((1.0, INK)));
            }
            Snap => {
                let arc: Vec<P> = (0..=12)
                    .map(|k| {
                        let a = std::f32::consts::PI * k as f32 / 12.0;
                        (8.0 - 4.5 * a.cos(), 7.0 - 4.5 * a.sin())
                    })
                    .collect();
                self.path(&arc, false, 2.6, INK);
                self.rect((2.2, 7.0), (4.8, 11.0), INK, None);
                self.rect((11.2, 7.0), (13.8, 11.0), INK, None);
                self.rect((2.2, 11.0), (4.8, 13.5), MID, None);
                self.rect((11.2, 11.0), (13.8, 13.5), MID, None);
            }
            Straighten => self.path(&[(2.0, 13.0), (6.0, 4.0), (14.0, 9.0)], false, 1.4, INK),
            Smooth => self.path(
                &[
                    (2.0, 12.0),
                    (4.0, 7.0),
                    (7.0, 5.0),
                    (9.5, 8.0),
                    (11.5, 11.0),
                    (14.0, 5.0),
                ],
                false,
                1.4,
                INK,
            ),
            Ink => self.path(
                &[
                    (2.0, 11.0),
                    (3.5, 7.0),
                    (5.0, 10.0),
                    (7.0, 5.0),
                    (9.0, 10.5),
                    (11.0, 6.0),
                    (12.5, 9.0),
                    (14.0, 6.5),
                ],
                false,
                1.2,
                INK,
            ),
            Distort => {
                let q = [(4.0, 3.0), (14.0, 4.5), (12.0, 13.0), (2.0, 12.0)];
                self.path(&q, true, 1.0, INK);
                for p in q {
                    self.rect(
                        (p.0 - 1.2, p.1 - 1.2),
                        (p.0 + 1.2, p.1 + 1.2),
                        LIGHT,
                        Some((0.8, INK)),
                    );
                }
            }
            RotateSkew => {
                // A tilted box with a turning arrow at its corner.
                self.path(
                    &[(4.0, 6.0), (11.0, 4.0), (13.0, 11.0), (6.0, 13.0)],
                    true,
                    1.0,
                    INK,
                );
                let arc: Vec<P> = (0..=8)
                    .map(|k| {
                        let a = (200.0 + 90.0 * k as f32 / 8.0).to_radians();
                        (8.5 + 7.0 * a.cos(), 8.5 + 7.0 * a.sin())
                    })
                    .collect();
                self.path(&arc, false, 1.0, BLUE);
                self.poly(&[(9.6, 0.6), (12.4, 1.9), (9.4, 3.4)], BLUE, None);
            }
            ScaleOnly => {
                // A small box inside a larger one, a diagonal arrow between.
                self.rect((2.5, 6.5), (9.5, 13.5), LIGHT, Some((1.0, INK)));
                self.path(&[(5.5, 2.5), (13.5, 2.5), (13.5, 10.5)], false, 1.0, INK);
                self.line((8.0, 8.0), (12.5, 3.5), 1.0, BLUE);
                self.poly(&[(13.5, 2.5), (13.2, 5.6), (10.4, 2.8)], BLUE, None);
            }
            Faucet => {
                self.rect((2.0, 4.0), (10.0, 7.0), MID, Some((1.0, INK)));
                self.rect((8.0, 7.0), (11.0, 9.5), MID, Some((1.0, INK)));
                self.rect((4.5, 2.0), (7.5, 4.0), DARK, None);
                self.poly(
                    &[(9.5, 11.0), (8.3, 13.6), (9.5, 14.8), (10.7, 13.6)],
                    INK,
                    None,
                );
            }
            LockFill => {
                // A gradient strip with a padlock, as legacy 5.5's button.
                for (k, c) in [LIGHT, SOFT, MID, DARK].into_iter().enumerate() {
                    let x = 2.0 + 3.0 * k as f32;
                    self.rect((x, 8.0), (x + 3.0, 14.0), c, None);
                }
                self.rect(
                    (2.0, 8.0),
                    (14.0, 14.0),
                    Color32::TRANSPARENT,
                    Some((1.0, INK)),
                );
                let arc: Vec<P> = (0..=8)
                    .map(|k| {
                        let a = std::f32::consts::PI * k as f32 / 8.0;
                        (10.5 - 1.8 * a.cos(), 4.5 - 2.2 * a.sin())
                    })
                    .collect();
                self.path(&arc, false, 1.2, INK);
                self.rect((8.0, 4.5), (13.0, 8.5), DARK, Some((0.8, INK)));
            }
            GapNone | GapSmall | GapMedium | GapLarge => {
                // Half the opening at the top, in radians.
                let open = match icon {
                    GapSmall => 0.25,
                    GapMedium => 0.6,
                    GapLarge => 1.05,
                    _ => 0.0,
                };
                let tau = std::f32::consts::TAU;
                let arc: Vec<P> = (0..=24)
                    .map(|k| {
                        let a = -tau / 4.0 + open + (tau - 2.0 * open) * k as f32 / 24.0;
                        (8.0 + 5.5 * a.cos(), 8.0 + 5.5 * a.sin())
                    })
                    .collect();
                self.path(&arc, open == 0.0, 1.6, INK);
            }
            Envelope => {
                // A dotted box with a bulging shape inside, as legacy 5.5's button.
                let dots = [
                    (2.0, 2.0),
                    (8.0, 2.0),
                    (14.0, 2.0),
                    (14.0, 8.0),
                    (14.0, 14.0),
                    (8.0, 14.0),
                    (2.0, 14.0),
                    (2.0, 8.0),
                ];
                for p in dots {
                    self.rect((p.0 - 1.0, p.1 - 1.0), (p.0 + 1.0, p.1 + 1.0), INK, None);
                }
                self.circle((8.5, 8.0), 4.2, LIGHT, Some((1.0, INK)));
            }
            LassoPolygon => {
                // A straight-edged loop with the lasso's tail, as legacy 5.5's button.
                let q = [
                    (2.0, 4.0),
                    (7.0, 7.0),
                    (14.0, 2.5),
                    (12.0, 11.0),
                    (5.0, 10.0),
                ];
                self.path(&q, true, 1.2, INK);
                self.path(&[(5.0, 10.0), (4.0, 12.5), (6.0, 14.5)], false, 1.2, INK);
            }
            MagicWand => self.magic_wand(false),
            MagicWandSettings => self.magic_wand(true),
            StrokeColor => self.pencil(0.0, 0.0, 0.9),
            FillColor => self.bucket(0.0, 0.0, 0.9),
            BlackWhite => {
                self.rect((5.5, 5.5), (13.0, 13.0), Color32::WHITE, Some((1.0, INK)));
                self.rect((2.5, 2.5), (9.5, 9.5), INK, None);
            }
            AlignLeft => self.align(false, 0),
            AlignHCenter => self.align(false, 1),
            AlignRight => self.align(false, 2),
            AlignTop => self.align(true, 0),
            AlignVCenter => self.align(true, 1),
            AlignBottom => self.align(true, 2),
            DistributeLeft => self.distribute(false, 0),
            DistributeHCenter => self.distribute(false, 1),
            DistributeRight => self.distribute(false, 2),
            DistributeTop => self.distribute(true, 0),
            DistributeVCenter => self.distribute(true, 1),
            DistributeBottom => self.distribute(true, 2),
            MatchWidth => self.match_size(false),
            MatchHeight => self.match_size(true),
            MatchBoth => {
                self.rect((5.5, 5.5), (14.5, 14.5), SOFT, Some((1.0, INK)));
                self.rect((1.5, 1.5), (10.5, 10.5), LIGHT, Some((1.0, INK)));
                self.arrow2(false, (2.5, 6.0), (9.5, 6.0));
                self.arrow2(true, (6.0, 2.5), (6.0, 9.5));
            }
            ScaleWidth => self.scale_arrow(false),
            ScaleHeight => self.scale_arrow(true),
            ConstrainOn => {
                self.link((5.6, 10.4));
                self.link((10.4, 5.6));
            }
            ConstrainOff => {
                self.link((4.3, 11.7));
                self.link((11.7, 4.3));
                self.line((6.5, 6.0), (7.5, 7.0), 1.0, INK);
                self.line((9.0, 8.5), (10.0, 9.5), 1.0, INK);
            }
            ResetScale => {
                let arc: Vec<P> = (0..=20)
                    .map(|k| {
                        let a = (-60.0 + 300.0 * k as f32 / 20.0).to_radians();
                        (8.0 + 5.2 * a.cos(), 8.0 + 5.2 * a.sin())
                    })
                    .collect();
                self.path(&arc, false, 1.5, INK);
                // The arrowhead at the arc's end (240°), pointing on along it.
                self.poly(&[(8.2, 1.9), (6.5, 5.4), (4.3, 1.6)], INK, None);
            }
            Rotate => {
                self.line((2.5, 13.5), (14.5, 13.5), 1.3, INK);
                self.line((2.5, 13.5), (11.0, 3.0), 1.3, INK);
                let arc: Vec<P> = (0..=10)
                    .map(|k| {
                        let a = (-51.0 * k as f32 / 10.0).to_radians();
                        (2.5 + 7.5 * a.cos(), 13.5 + 7.5 * a.sin())
                    })
                    .collect();
                self.path(&arc, false, 1.0, INK);
            }
            SkewH => self.poly(
                &[(6.0, 3.0), (15.0, 3.0), (10.0, 13.0), (1.0, 13.0)],
                SOFT,
                Some((1.1, INK)),
            ),
            SkewV => self.poly(
                &[(3.0, 6.0), (13.0, 1.0), (13.0, 10.0), (3.0, 15.0)],
                SOFT,
                Some((1.1, INK)),
            ),
            DuplicateTransform => {
                self.rect((1.5, 6.5), (9.5, 14.5), SOFT, Some((1.0, INK)));
                let r = rotated_square((10.0, 6.5), 4.2, 25.0);
                self.poly(&r, LIGHT, Some((1.0, INK)));
            }
            RemoveTransform => {
                let r = rotated_square((8.0, 8.0), 5.2, 25.0);
                self.path(&r, true, 1.0, MID);
                self.rect((3.5, 3.5), (12.5, 12.5), SOFT, Some((1.1, INK)));
                self.line((6.0, 6.0), (10.0, 10.0), 1.3, INK);
                self.line((10.0, 6.0), (6.0, 10.0), 1.3, INK);
            }
            RegistrationCorner => self.registration(false),
            RegistrationCenter => self.registration(true),
            Crosshair => {
                self.line((8.0, 1.0), (8.0, 15.0), 1.0, INK);
                self.line((1.0, 8.0), (15.0, 8.0), 1.0, INK);
                self.circle((8.0, 8.0), 3.5, Color32::TRANSPARENT, Some((1.0, INK)));
            }
            NewLayer => {
                self.rect((2.5, 1.5), (11.0, 13.5), LIGHT, Some((1.0, INK)));
                self.plus((12.0, 12.0));
            }
            NewFolder => {
                self.folder(TAN);
                self.plus((12.0, 12.0));
            }
            Trash => {
                self.poly(
                    &[(3.5, 5.0), (12.5, 5.0), (11.5, 15.0), (4.5, 15.0)],
                    SOFT,
                    Some((1.0, INK)),
                );
                for x in [6.3, 8.0, 9.7] {
                    self.line((x, 7.0), (x, 13.0), 0.9, DARK);
                }
                self.rect((2.0, 3.0), (14.0, 4.8), INK, None);
                self.rect(
                    (6.0, 1.3),
                    (10.0, 3.0),
                    Color32::TRANSPARENT,
                    Some((1.0, INK)),
                );
            }
            Rewind => {
                self.rect((2.5, 3.5), (4.3, 12.5), INK, None);
                self.poly(&[(4.3, 8.0), (13.0, 3.5), (13.0, 12.5)], INK, None);
            }
            StepBack => {
                self.poly(&[(2.5, 8.0), (10.0, 3.5), (10.0, 12.5)], INK, None);
                self.rect((11.5, 3.5), (13.3, 12.5), INK, None);
            }
            Play => self.poly(&[(4.0, 2.5), (13.5, 8.0), (4.0, 13.5)], INK, None),
            Pause => {
                self.rect((4.0, 3.0), (6.8, 13.0), INK, None);
                self.rect((9.2, 3.0), (12.0, 13.0), INK, None);
            }
            StepForward => {
                self.rect((2.7, 3.5), (4.5, 12.5), INK, None);
                self.poly(&[(6.0, 3.5), (13.5, 8.0), (6.0, 12.5)], INK, None);
            }
            GoToEnd => {
                self.poly(&[(3.0, 3.5), (11.7, 8.0), (3.0, 12.5)], INK, None);
                self.rect((11.7, 3.5), (13.5, 12.5), INK, None);
            }
            // Legacy 5.5's: the playhead, a red line through a small box.
            CenterFrame => {
                let red = Color32::from_rgb(0xd8, 0x20, 0x20);
                self.path(&[(8.0, 1.5), (8.0, 14.5)], false, 1.2, red);
                self.rect((6.2, 5.5), (9.8, 10.5), Color32::WHITE, Some((1.2, red)));
            }
            // Legacy 5.5's: an arrow along the bottom that turns back over the top.
            Loop => {
                self.path(
                    &[
                        (10.5, 4.5),
                        (4.0, 4.5),
                        (2.0, 6.5),
                        (2.0, 9.5),
                        (4.0, 11.5),
                        (11.0, 11.5),
                    ],
                    false,
                    1.6,
                    INK,
                );
                self.poly(&[(10.5, 8.5), (14.5, 11.5), (10.5, 14.5)], INK, None);
            }
            OnionSkin => {
                self.rect((1.5, 1.5), (10.0, 10.0), MID, None);
                self.rect((6.0, 6.0), (14.5, 14.5), INK, None);
            }
            OnionOutlines => {
                self.rect(
                    (1.5, 1.5),
                    (10.0, 10.0),
                    Color32::TRANSPARENT,
                    Some((1.0, MID)),
                );
                self.rect(
                    (6.0, 6.0),
                    (14.5, 14.5),
                    Color32::TRANSPARENT,
                    Some((1.3, INK)),
                );
            }
            EditMultiple => {
                self.rect((1.5, 3.5), (7.5, 12.5), SOFT, Some((1.2, INK)));
                self.rect((8.5, 3.5), (14.5, 12.5), SOFT, Some((1.2, INK)));
            }
            OnionMarkers => {
                self.path(
                    &[(5.0, 2.5), (2.5, 2.5), (2.5, 13.5), (5.0, 13.5)],
                    false,
                    1.4,
                    INK,
                );
                self.path(
                    &[(11.0, 2.5), (13.5, 2.5), (13.5, 13.5), (11.0, 13.5)],
                    false,
                    1.4,
                    INK,
                );
                self.circle((8.0, 8.0), 1.4, INK, None);
            }
            Eye => {
                let mut lens: Vec<P> = (0..=12)
                    .map(|k| {
                        let t = k as f32 / 12.0;
                        (1.5 + 13.0 * t, 8.0 - 4.2 * (std::f32::consts::PI * t).sin())
                    })
                    .collect();
                lens.extend((1..12).rev().map(|k| {
                    let t = k as f32 / 12.0;
                    (1.5 + 13.0 * t, 8.0 + 4.2 * (std::f32::consts::PI * t).sin())
                }));
                self.poly(&lens, LIGHT, None);
                self.circle((8.0, 8.0), 2.6, INK, None);
                self.path(&lens, true, 1.1, INK);
            }
            Padlock => {
                let arc: Vec<P> = (0..=10)
                    .map(|k| {
                        let a = std::f32::consts::PI * k as f32 / 10.0;
                        (8.0 - 3.2 * a.cos(), 7.0 - 4.2 * a.sin())
                    })
                    .collect();
                self.path(&arc, false, 1.5, INK);
                self.rect((3.0, 7.0), (13.0, 14.5), INK, None);
                self.circle((8.0, 10.2), 1.2, LIGHT, None);
                self.rect((7.5, 10.5), (8.5, 12.8), LIGHT, None);
            }
            Hidden => {
                self.line((3.5, 3.5), (12.5, 12.5), 2.0, RED);
                self.line((12.5, 3.5), (3.5, 12.5), 2.0, RED);
            }
            OutlineBox => self.rect(
                (3.0, 3.0),
                (13.0, 13.0),
                Color32::TRANSPARENT,
                Some((1.4, INK)),
            ),
            NewSymbol => {
                self.gear((7.0, 7.0), 4.6);
                self.plus((12.2, 12.2));
            }
            Properties => {
                self.circle((8.0, 8.0), 6.3, BLUE, None);
                self.circle((8.0, 4.6), 1.2, Color32::WHITE, None);
                self.rect((7.0, 6.8), (9.0, 12.3), Color32::WHITE, None);
            }
            LibMovieClip => self.gear((8.0, 8.0), 6.0),
            LibGraphic => {
                self.poly(&[(1.5, 14.0), (6.0, 5.5), (10.5, 14.0)], BLUE, None);
                self.circle((11.0, 5.5), 3.5, PALE_BLUE, Some((0.9, BLUE)));
                self.rect((8.5, 10.0), (14.5, 14.5), PALE_BLUE, Some((0.9, BLUE)));
            }
            LibButton => {
                self.stick((6.5, 9.0), (6.5, 2.2), 2.4, PALE_BLUE, Some((0.9, BLUE)));
                self.circle((6.5, 2.2), 1.2, PALE_BLUE, Some((0.9, BLUE)));
                self.poly(
                    &[
                        (4.0, 8.0),
                        (13.0, 7.5),
                        (13.0, 12.0),
                        (11.0, 14.8),
                        (5.5, 14.8),
                        (3.2, 11.0),
                    ],
                    PALE_BLUE,
                    Some((0.9, BLUE)),
                );
                self.stick((6.5, 9.5), (6.5, 3.0), 1.4, PALE_BLUE, None);
                for x in [8.8, 11.0] {
                    self.line((x, 7.8), (x, 10.0), 0.8, BLUE);
                }
            }
            LibBitmap => {
                self.rect((1.5, 2.5), (14.5, 13.5), Color32::WHITE, Some((1.0, INK)));
                self.circle((11.2, 5.5), 1.5, SUN, None);
                self.poly(&[(2.5, 12.5), (6.8, 6.0), (10.5, 12.5)], GREEN, None);
                self.poly(&[(8.0, 12.5), (11.2, 8.5), (13.5, 12.5)], GREEN, None);
            }
            LibSound => {
                self.rect((1.5, 6.0), (4.5, 10.0), INK, None);
                self.poly(
                    &[(4.5, 6.0), (8.5, 2.5), (8.5, 13.5), (4.5, 10.0)],
                    INK,
                    None,
                );
                for r in [3.0, 5.5] {
                    let arc: Vec<P> = (0..=8)
                        .map(|k| {
                            let a = (-45.0 + 90.0 * k as f32 / 8.0f32).to_radians();
                            (8.5 + r * a.cos(), 8.0 + r * a.sin())
                        })
                        .collect();
                    self.path(&arc, false, 1.1, INK);
                }
            }
            LibVideo => {
                self.circle((4.0, 4.0), 2.2, Color32::TRANSPARENT, Some((1.0, INK)));
                self.circle((8.6, 4.0), 2.2, Color32::TRANSPARENT, Some((1.0, INK)));
                self.rect((1.5, 6.5), (10.5, 13.5), INK, None);
                self.poly(
                    &[(10.5, 8.8), (14.5, 6.5), (14.5, 13.5), (10.5, 11.2)],
                    DARK,
                    None,
                );
            }
            LibFont => {
                self.stick((2.8, 14.0), (8.0, 2.0), 2.0, INK, None);
                self.stick((8.0, 2.0), (13.2, 14.0), 2.0, INK, None);
                self.line((5.2, 10.0), (10.8, 10.0), 1.5, INK);
            }
            LibFolder => self.folder(TAN),
            KindShape => {
                self.rect((1.5, 1.5), (10.5, 10.5), SOFT, Some((0.9, DARK)));
                self.circle((10.0, 10.0), 4.8, MID, Some((0.9, DARK)));
            }
            KindMixed => {
                self.rect((1.0, 1.0), (7.0, 7.0), LIGHT, Some((0.8, DARK)));
                self.poly(
                    &[(9.0, 7.0), (12.0, 1.0), (15.0, 7.0)],
                    MID,
                    Some((0.8, DARK)),
                );
                self.circle((4.0, 12.0), 3.0, MID, Some((0.8, DARK)));
                self.rect((9.0, 9.0), (15.0, 15.0), LIGHT, Some((0.8, DARK)));
            }
            KindFrame => {
                self.rect((0.5, 3.0), (15.5, 15.0), LIGHT, Some((0.8, DARK)));
                for x in [3.5, 6.5, 9.5, 12.5] {
                    self.line((x, 3.0), (x, 15.0), 0.6, MID);
                }
                self.rect((6.5, 3.0), (9.5, 15.0), SOFT, Some((0.8, DARK)));
                self.line((8.0, 0.5), (8.0, 15.0), 1.2, RED);
            }
            TextAlignLeft => self.text_lines(0),
            TextAlignCenter => self.text_lines(1),
            TextAlignRight => self.text_lines(2),
            TextJustify => self.text_lines(3),
            TextIndent => {
                self.line((1.5, 3.5), (5.0, 3.5), 1.1, INK);
                self.poly(&[(6.0, 3.5), (4.2, 2.0), (4.2, 5.0)], INK, None);
                self.line((7.5, 3.5), (14.5, 3.5), 1.2, INK);
                for y in [6.8, 10.1, 13.4] {
                    self.line((1.5, y), (14.5, y), 1.2, INK);
                }
            }
            LineSpacing => {
                for y in [2.5, 8.0, 13.5] {
                    self.line((6.0, y), (14.5, y), 1.2, INK);
                }
                self.arrow2(true, (2.5, 2.5), (2.5, 13.5));
            }
            MarginLeft => {
                self.line((1.5, 1.5), (1.5, 14.5), 1.2, INK);
                self.line((2.0, 8.0), (4.5, 8.0), 1.0, INK);
                self.poly(&[(5.8, 8.0), (4.0, 6.5), (4.0, 9.5)], INK, None);
                for y in [3.0, 5.5, 8.0, 10.5, 13.0] {
                    self.line((7.0, y), (14.5, y), 1.1, INK);
                }
            }
            MarginRight => {
                self.line((14.5, 1.5), (14.5, 14.5), 1.2, INK);
                self.line((14.0, 8.0), (11.5, 8.0), 1.0, INK);
                self.poly(&[(10.2, 8.0), (12.0, 6.5), (12.0, 9.5)], INK, None);
                for y in [3.0, 5.5, 8.0, 10.5, 13.0] {
                    self.line((1.5, y), (9.0, y), 1.1, INK);
                }
            }
            TextSelectable => {
                self.rect((1.0, 2.5), (15.0, 13.5), PALE_BLUE, None);
                self.stick((2.2, 12.0), (5.0, 4.0), 1.5, INK, None);
                self.stick((5.0, 4.0), (7.8, 12.0), 1.5, INK, None);
                self.line((3.4, 9.3), (6.6, 9.3), 1.1, INK);
                self.line((9.8, 3.5), (9.8, 12.2), 1.5, INK);
                self.circle((11.9, 9.6), 2.2, Color32::TRANSPARENT, Some((1.4, INK)));
            }
            TextHtml => {
                self.path(&[(6.5, 3.5), (2.0, 8.0), (6.5, 12.5)], false, 1.6, INK);
                self.path(&[(9.5, 3.5), (14.0, 8.0), (9.5, 12.5)], false, 1.6, INK);
            }
            TextBorder => {
                self.rect((1.5, 2.0), (14.5, 14.0), Color32::WHITE, Some((1.2, INK)));
                for y in [5.5, 8.0, 10.5] {
                    self.line((4.0, y), (12.0, y), 1.0, DARK);
                }
            }
            FilterPresets => {
                self.rect((4.5, 1.5), (14.5, 11.0), SOFT, Some((0.9, INK)));
                self.rect((1.5, 4.5), (11.5, 14.5), LIGHT, Some((1.0, INK)));
                for y in [7.5, 10.0, 12.5] {
                    self.line((3.5, y), (9.5, y), 1.0, DARK);
                }
            }
            Clipboard => {
                self.rect((2.5, 3.0), (13.5, 15.0), MID, Some((1.0, INK)));
                self.rect((4.5, 5.0), (11.5, 13.5), Color32::WHITE, None);
                self.rect((5.5, 1.5), (10.5, 4.3), INK, None);
                for y in [7.5, 9.5, 11.5] {
                    self.line((5.8, y), (10.2, y), 0.9, DARK);
                }
            }
            KeyPrev => self.poly(&[(11.5, 3.0), (4.0, 8.0), (11.5, 13.0)], INK, None),
            KeyNext => self.poly(&[(4.5, 3.0), (12.0, 8.0), (4.5, 13.0)], INK, None),
            KeyAdd => self.poly(
                &[(8.0, 2.0), (14.0, 8.0), (8.0, 14.0), (2.0, 8.0)],
                LIGHT,
                Some((1.3, INK)),
            ),
            KeyRemove => self.poly(
                &[(8.0, 2.0), (14.0, 8.0), (8.0, 14.0), (2.0, 8.0)],
                INK,
                None,
            ),
            Minus => self.line((3.0, 8.0), (13.0, 8.0), 2.0, INK),
            PanelMenu => {
                for y in [4.0, 7.0, 10.0] {
                    self.line((1.5, y), (10.0, y), 1.3, INK);
                }
                self.poly(&[(11.0, 9.0), (15.0, 9.0), (13.0, 12.0)], INK, None);
            }
            Close => {
                self.line((4.0, 4.0), (12.0, 12.0), 1.4, INK);
                self.line((12.0, 4.0), (4.0, 12.0), 1.4, INK);
            }
            NoColor => {
                self.rect((2.0, 2.0), (14.0, 14.0), Color32::WHITE, Some((1.0, INK)));
                self.line((2.6, 13.4), (13.4, 2.6), 1.6, RED);
            }
            ColorWheel => {
                // Twelve hue wedges around a white centre.
                for k in 0..12 {
                    let a0 = (k as f32 * 30.0 - 90.0).to_radians();
                    let a1 = ((k + 1) as f32 * 30.0 - 90.0).to_radians();
                    let col = egui::ecolor::Hsva::new(k as f32 / 12.0, 1.0, 1.0, 1.0).into();
                    self.poly(
                        &[
                            (8.0, 8.0),
                            (8.0 + 6.5 * a0.cos(), 8.0 + 6.5 * a0.sin()),
                            (8.0 + 6.5 * a1.cos(), 8.0 + 6.5 * a1.sin()),
                        ],
                        col,
                        None,
                    );
                }
                self.circle((8.0, 8.0), 2.2, Color32::WHITE, None);
                self.circle((8.0, 8.0), 6.5, Color32::TRANSPARENT, Some((0.8, INK)));
            }
            GradientSwatch => {
                self.ramp((2.0, 2.0), (14.0, 14.0), INK, Color32::WHITE);
                self.rect(
                    (2.0, 2.0),
                    (14.0, 14.0),
                    Color32::TRANSPARENT,
                    Some((1.0, INK)),
                );
            }
            Settings => self.gear_colored((8.0, 8.0), 6.5, DARK),
            Wrench => {
                self.stick((2.5, 13.5), (9.0, 7.0), 2.8, DARK, Some((0.8, INK)));
                // The head: a thick ring open toward the top right (the jaw).
                let jaw: Vec<P> = (0..=14)
                    .map(|k| {
                        let a = (5.0 + 280.0 * k as f32 / 14.0).to_radians();
                        (10.8 + 3.0 * a.cos(), 5.2 + 3.0 * a.sin())
                    })
                    .collect();
                self.path(&jaw, false, 2.6, DARK);
            }
            ArrowUp => {
                self.poly(&[(8.0, 2.0), (14.0, 8.5), (2.0, 8.5)], INK, None);
                self.rect((6.0, 8.0), (10.0, 14.0), INK, None);
            }
            ArrowDown => {
                self.poly(&[(8.0, 14.0), (14.0, 7.5), (2.0, 7.5)], INK, None);
                self.rect((6.0, 2.0), (10.0, 8.0), INK, None);
            }
            ArrowLeft => {
                self.poly(&[(2.0, 8.0), (8.5, 2.0), (8.5, 14.0)], INK, None);
                self.rect((8.0, 6.0), (14.0, 10.0), INK, None);
            }
            ArrowRight => {
                self.poly(&[(14.0, 8.0), (7.5, 2.0), (7.5, 14.0)], INK, None);
                self.rect((2.0, 6.0), (8.0, 10.0), INK, None);
            }
            PanelProject => {
                self.folder(TAN);
                self.rect((8.0, 9.0), (14.5, 15.0), LIGHT, Some((0.8, INK)));
                for y in [11.0, 13.0] {
                    self.line((9.5, y), (13.0, y), 0.8, DARK);
                }
            }
            ProjNewFile => {
                self.rect((2.5, 1.5), (11.0, 13.5), LIGHT, Some((1.0, INK)));
                for y in [4.5, 7.0, 9.5] {
                    self.line((4.5, y), (9.0, y), 0.8, DARK);
                }
                self.plus((12.0, 12.0));
            }
            ProjNewClass => {
                self.rect((2.5, 1.5), (11.0, 13.5), LIGHT, Some((1.0, INK)));
                self.path(&[(7.5, 4.5), (5.0, 7.5), (7.5, 10.5)], false, 1.1, BLUE);
                self.plus((12.0, 12.0));
            }
            ProjPin => {
                self.poly(
                    &[(5.0, 2.0), (11.0, 2.0), (10.0, 8.0), (6.0, 8.0)],
                    MID,
                    Some((0.9, INK)),
                );
                self.rect((3.5, 8.0), (12.5, 9.6), DARK, None);
                self.line((8.0, 9.6), (8.0, 15.0), 1.2, INK);
            }
            ProjFla | ProjDefaultFla => {
                self.rect((2.5, 1.5), (13.5, 14.5), RED, Some((0.8, INK)));
                self.line((5.5, 5.0), (5.5, 12.0), 1.4, Color32::WHITE);
                self.line((5.5, 5.0), (9.0, 5.0), 1.4, Color32::WHITE);
                self.line((5.5, 8.3), (8.3, 8.3), 1.4, Color32::WHITE);
                self.line((10.0, 6.0), (10.0, 12.0), 1.4, Color32::WHITE);
                if icon == ProjDefaultFla {
                    let star: Vec<P> = (0..10)
                        .map(|k| {
                            let a = (-90.0 + 36.0 * k as f32).to_radians();
                            let r = if k % 2 == 0 { 3.6 } else { 1.5 };
                            (3.6 + r * a.cos(), 3.6 + r * a.sin())
                        })
                        .collect();
                    self.path(&star, true, 0.8, INK);
                    for k in 0..5 {
                        let a = (-90.0 + 72.0 * k as f32).to_radians();
                        let b = (-90.0 + 72.0 * k as f32 + 36.0).to_radians();
                        let c = (-90.0 + 72.0 * k as f32 - 36.0).to_radians();
                        self.poly(
                            &[
                                (3.6 + 3.6 * a.cos(), 3.6 + 3.6 * a.sin()),
                                (3.6 + 1.5 * b.cos(), 3.6 + 1.5 * b.sin()),
                                (3.6, 3.6),
                                (3.6 + 1.5 * c.cos(), 3.6 + 1.5 * c.sin()),
                            ],
                            SUN,
                            None,
                        );
                    }
                }
            }
            FolderUp => {
                self.folder(TAN);
                self.poly(&[(8.0, 6.0), (11.5, 9.5), (4.5, 9.5)], INK, None);
                self.rect((7.0, 9.3), (9.0, 12.0), INK, None);
            }
            CueImport => self.folder(MID),
            CueExport => {
                self.rect((2.5, 2.5), (13.5, 13.5), MID, Some((1.0, INK)));
                self.rect((5.0, 2.5), (11.0, 6.5), DARK, None);
                self.rect((4.5, 9.0), (11.5, 13.5), LIGHT, Some((1.0, INK)));
            }
            Swc => {
                self.rect(
                    (2.5, 2.5),
                    (13.5, 13.5),
                    Color32::from_rgb(0xc8, 0x1e, 0x1e),
                    Some((0.8, INK)),
                );
                self.path(
                    &[(5.0, 11.0), (8.0, 5.0), (11.0, 11.0)],
                    false,
                    1.4,
                    Color32::WHITE,
                );
            }
            Document => {
                self.poly(
                    &[
                        (3.0, 1.5),
                        (10.0, 1.5),
                        (13.0, 4.5),
                        (13.0, 14.5),
                        (3.0, 14.5),
                    ],
                    Color32::WHITE,
                    Some((1.0, INK)),
                );
                self.poly(
                    &[(10.0, 1.5), (13.0, 4.5), (10.0, 4.5)],
                    SOFT,
                    Some((0.8, INK)),
                );
                for y in [7.5, 9.5, 11.5] {
                    self.line((5.0, y), (11.0, y), 0.9, MID);
                }
            }
            Plus => {
                self.line((3.0, 8.0), (13.0, 8.0), 2.0, INK);
                self.line((8.0, 3.0), (8.0, 13.0), 2.0, INK);
            }
            AddNested => {
                for y in [2.0, 4.5, 7.0] {
                    self.line((2.5, y), (2.5, y + 1.3), 1.0, DARK);
                }
                self.line((3.5, 9.5), (4.8, 9.5), 1.0, DARK);
                self.line((6.0, 10.0), (14.0, 10.0), 2.0, INK);
                self.line((10.0, 6.0), (10.0, 14.0), 2.0, INK);
            }
            TweenWarning => {
                self.poly(
                    &[(8.0, 1.5), (14.8, 14.0), (1.2, 14.0)],
                    Color32::from_rgb(0xf5, 0xc8, 0x1e),
                    Some((1.0, INK)),
                );
                self.line((8.0, 5.5), (8.0, 9.8), 1.6, INK);
                self.circle((8.0, 11.9), 0.9, INK, None);
            }
            PanelProperties => {
                self.rect((3.0, 1.5), (13.0, 14.5), LIGHT, Some((1.0, INK)));
                self.rect((5.0, 4.0), (7.5, 6.5), DARK, None);
                for y in [4.6, 6.0] {
                    self.line((8.5, y), (11.0, y), 0.9, DARK);
                }
                for y in [9.0, 11.0, 13.0] {
                    self.line((5.0, y), (11.0, y), 0.9, DARK);
                }
            }
            PanelLibrary => {
                for (x0, x1, top, c) in [
                    (1.5, 5.0, 3.0, DARK),
                    (5.5, 9.0, 1.5, MID),
                    (9.5, 13.0, 4.0, INK),
                ] {
                    self.rect((x0, top), (x1, 14.5), c, Some((0.8, INK)));
                    self.line((x0 + 0.6, top + 2.0), (x1 - 0.6, top + 2.0), 0.8, LIGHT);
                }
                self.poly(
                    &[(13.0, 5.0), (14.8, 5.6), (14.8, 14.5), (13.0, 14.5)],
                    SOFT,
                    Some((0.8, INK)),
                );
            }
            PanelHistory => {
                self.circle((8.0, 8.5), 6.0, LIGHT, Some((1.2, INK)));
                self.line((8.0, 8.5), (8.0, 4.8), 1.3, INK);
                self.line((8.0, 8.5), (11.0, 10.0), 1.3, INK);
                self.poly(&[(1.0, 3.0), (5.0, 2.5), (2.5, 6.0)], INK, None);
            }
            PanelColor => {
                let pal = ellipse(8.0, 8.5, 7.0, 5.6, 28);
                self.poly(&pal, DARK, None);
                self.poly(&ellipse(7.0, 7.3, 5.0, 3.6, 20), MID, None);
                self.path(&pal, true, 0.9, INK);
                self.circle((10.8, 11.3), 1.5, SOFT, Some((0.8, INK)));
                for (x, y) in [(4.3, 7.0), (6.8, 4.9), (9.9, 4.9), (12.3, 7.4), (5.0, 10.5)] {
                    self.circle((x, y), 1.2, Color32::WHITE, None);
                }
            }
            PanelSwatches => {
                let cells = [
                    INK,
                    MID,
                    DARK,
                    Color32::WHITE,
                    MID,
                    INK,
                    Color32::WHITE,
                    DARK,
                    Color32::WHITE,
                    DARK,
                    INK,
                    MID,
                ];
                for (k, c) in cells.into_iter().enumerate() {
                    let (u, v) = ((k % 4) as f32, (k / 4) as f32);
                    let (x, y) = (1.5 + u * 3.3, 3.0 + v * 3.3);
                    self.rect((x, y), (x + 3.0, y + 3.0), c, None);
                }
                self.rect(
                    (1.3, 2.8),
                    (14.7, 13.2),
                    Color32::TRANSPARENT,
                    Some((0.8, INK)),
                );
            }
            PanelAlign => {
                self.line((2.0, 1.5), (2.0, 14.5), 1.4, INK);
                self.rect((3.0, 3.0), (11.0, 7.0), MID, Some((0.8, INK)));
                self.rect((3.0, 9.0), (14.5, 13.0), INK, None);
            }
            PanelInfo => {
                self.circle((8.0, 8.0), 6.8, DARK, None);
                self.circle((7.0, 6.8), 4.8, Color32::from_gray(0x77), None);
                self.circle((8.0, 8.0), 6.8, Color32::TRANSPARENT, Some((0.8, INK)));
                self.circle((8.0, 4.8), 1.2, Color32::WHITE, None);
                self.rect((7.0, 6.9), (9.0, 12.0), Color32::WHITE, None);
                self.rect((6.3, 11.0), (9.7, 12.0), Color32::WHITE, None);
            }
            PanelTransform => {
                self.rect((3.0, 3.0), (13.0, 13.0), Color32::WHITE, Some((0.8, MID)));
                for p in [
                    (3.0, 3.0),
                    (13.0, 3.0),
                    (3.0, 13.0),
                    (13.0, 13.0),
                    (8.0, 3.0),
                    (8.0, 13.0),
                    (3.0, 8.0),
                    (13.0, 8.0),
                ] {
                    self.rect((p.0 - 1.3, p.1 - 1.3), (p.0 + 1.3, p.1 + 1.3), INK, None);
                }
            }
            PanelScene => {
                self.rect((1.5, 6.0), (14.5, 14.0), DARK, Some((0.9, INK)));
                self.poly(
                    &[(1.5, 3.8), (13.8, 1.0), (14.5, 3.6), (2.2, 6.4)],
                    SOFT,
                    Some((0.9, INK)),
                );
                for x in [5.0, 9.0] {
                    self.line((x, 3.0), (x + 1.2, 5.2), 1.0, INK);
                }
                self.rect((3.5, 8.5), (12.5, 11.5), MID, None);
            }
            PanelAccessibility => {
                self.circle((8.0, 8.0), 6.8, LIGHT, Some((1.1, INK)));
                self.circle((8.0, 4.3), 1.3, INK, None);
                self.line((4.0, 6.6), (12.0, 6.6), 1.3, INK);
                self.line((8.0, 6.6), (8.0, 9.6), 1.3, INK);
                self.line((8.0, 9.6), (5.8, 13.0), 1.3, INK);
                self.line((8.0, 9.6), (10.2, 13.0), 1.3, INK);
            }
            PanelMovieExplorer => {
                self.rect((1.5, 1.5), (6.5, 5.5), DARK, Some((0.8, INK)));
                self.line((4.0, 5.5), (4.0, 13.0), 1.0, INK);
                for y in [9.0, 13.0] {
                    self.line((4.0, y), (7.0, y), 1.0, INK);
                    self.rect((7.0, y - 1.8), (14.5, y + 1.8), MID, Some((0.8, INK)));
                }
            }
            PanelComponents => {
                self.cube((4.5, 9.5), 3.2);
                self.cube((11.5, 9.5), 3.2);
                self.cube((8.0, 4.6), 3.2);
            }
            PanelComponentInspector => {
                self.cube((5.0, 6.0), 3.6);
                for y in [10.5, 12.5, 14.5] {
                    self.line((8.0, y), (15.0, y), 1.0, INK);
                }
            }
            PanelCodeSnippets => {
                self.rect((6.5, 1.5), (14.5, 12.5), LIGHT, Some((0.9, INK)));
                for y in [4.0, 6.0, 8.0, 10.0] {
                    self.line((8.5, y), (13.0, y), 0.8, DARK);
                }
                self.path(
                    &[
                        (3.5, 7.0),
                        (2.3, 7.5),
                        (2.3, 10.0),
                        (1.0, 11.0),
                        (2.3, 12.0),
                        (2.3, 14.5),
                        (3.5, 15.0),
                    ],
                    false,
                    1.2,
                    INK,
                );
                self.path(
                    &[
                        (5.0, 7.0),
                        (6.2, 7.5),
                        (6.2, 10.0),
                        (7.5, 11.0),
                        (6.2, 12.0),
                        (6.2, 14.5),
                        (5.0, 15.0),
                    ],
                    false,
                    1.2,
                    INK,
                );
            }
            PanelStrings => {
                self.stick((1.5, 13.5), (5.5, 2.5), 1.8, INK, None);
                self.stick((5.5, 2.5), (9.5, 13.5), 1.8, INK, None);
                self.line((3.3, 9.5), (7.7, 9.5), 1.3, INK);
                self.circle((12.3, 11.0), 2.4, Color32::TRANSPARENT, Some((1.3, INK)));
                self.line((14.7, 8.5), (14.7, 13.5), 1.3, INK);
            }
            PanelMotionPresets => {
                self.circle((4.5, 11.5), 3.2, DARK, Some((0.8, INK)));
                self.circle((9.0, 7.5), 2.4, MID, Some((0.8, INK)));
                self.circle((12.5, 4.0), 1.8, SOFT, Some((0.8, INK)));
            }
            PanelActions => {
                self.rect((3.0, 1.5), (13.0, 14.5), LIGHT, Some((1.0, INK)));
                self.path(
                    &[
                        (10.5, 4.0),
                        (9.0, 3.6),
                        (8.0, 4.6),
                        (7.6, 8.0),
                        (7.0, 11.5),
                        (5.8, 12.6),
                        (4.6, 12.2),
                    ],
                    false,
                    1.4,
                    INK,
                );
                self.line((5.6, 7.3), (10.0, 7.3), 1.2, INK);
            }
            ActAdd => {
                self.rect((6.0, 1.5), (10.0, 14.5), BLUE, Some((0.8, INK)));
                self.rect((1.5, 6.0), (14.5, 10.0), BLUE, Some((0.8, INK)));
                self.rect((6.4, 6.4), (9.6, 9.6), BLUE, None);
            }
            ActFind => {
                self.line((9.5, 9.5), (14.5, 14.5), 2.4, TAN);
                self.line((9.5, 9.5), (14.5, 14.5), 0.6, INK);
                self.circle((6.5, 6.5), 4.5, LIGHT, Some((1.2, BLUE)));
                self.text_glyph_a();
            }
            ActTarget => {
                self.circle((8.0, 8.0), 5.0, Color32::TRANSPARENT, Some((1.2, INK)));
                self.line((8.0, 1.0), (8.0, 15.0), 1.0, INK);
                self.line((1.0, 8.0), (15.0, 8.0), 1.0, INK);
            }
            ActCheck => {
                self.path(&[(2.0, 8.5), (6.0, 12.5), (14.0, 3.5)], false, 2.6, BLUE);
            }
            ActFormat => {
                for (i, w) in [12.0, 12.0, 9.0, 12.0, 10.0, 12.0].iter().enumerate() {
                    let y = 2.5 + i as f32 * 2.2;
                    self.line((2.0, y), (2.0 + w, y), 1.2, INK);
                }
            }
            ActHint => {
                self.path(
                    &[(4.0, 2.0), (2.0, 5.0), (2.0, 11.0), (4.0, 14.0)],
                    false,
                    1.2,
                    INK,
                );
                self.rect((6.0, 3.0), (14.5, 10.0), SUN, Some((0.9, INK)));
                self.poly(
                    &[(8.0, 10.0), (11.0, 10.0), (8.0, 13.0)],
                    SUN,
                    Some((0.9, INK)),
                );
                self.line((7.8, 5.3), (12.8, 5.3), 0.9, INK);
                self.line((7.8, 7.6), (11.5, 7.6), 0.9, INK);
            }
            ActDebug => {
                self.path(
                    &[(3.0, 2.0), (3.0, 7.0), (6.0, 10.0), (9.0, 7.0), (9.0, 2.0)],
                    false,
                    1.2,
                    INK,
                );
                self.path(
                    &[(6.0, 10.0), (6.0, 12.5), (9.0, 14.0), (12.0, 12.0)],
                    false,
                    1.2,
                    INK,
                );
                self.circle((12.5, 10.0), 2.0, LIGHT, Some((1.2, INK)));
            }
            ActCollapseBraces => {
                self.inward_arrows();
                self.path(
                    &[
                        (5.0, 9.0),
                        (4.0, 10.0),
                        (4.0, 11.5),
                        (3.0, 12.0),
                        (4.0, 12.5),
                        (4.0, 14.0),
                        (5.0, 15.0),
                    ],
                    false,
                    1.0,
                    INK,
                );
                self.path(
                    &[
                        (11.0, 9.0),
                        (12.0, 10.0),
                        (12.0, 11.5),
                        (13.0, 12.0),
                        (12.0, 12.5),
                        (12.0, 14.0),
                        (11.0, 15.0),
                    ],
                    false,
                    1.0,
                    INK,
                );
            }
            ActCollapseSelection => {
                self.inward_arrows();
                for x in [3.0, 6.0, 9.0, 12.0] {
                    self.line((x, 9.0), (x + 1.5, 9.0), 1.0, INK);
                    self.line((x, 14.5), (x + 1.5, 14.5), 1.0, INK);
                }
                self.line((3.0, 9.0), (3.0, 14.5), 1.0, INK);
                self.line((13.5, 9.0), (13.5, 14.5), 1.0, INK);
            }
            ActExpandAll => {
                self.line((2.0, 4.0), (14.0, 4.0), 1.2, BLUE);
                self.poly(&[(1.0, 4.0), (4.0, 2.0), (4.0, 6.0)], BLUE, None);
                self.poly(&[(15.0, 4.0), (12.0, 2.0), (12.0, 6.0)], BLUE, None);
                self.line((8.0, 8.0), (8.0, 15.0), 1.2, INK);
                self.line((5.0, 9.5), (11.0, 13.5), 1.2, INK);
                self.line((11.0, 9.5), (5.0, 13.5), 1.2, INK);
            }
            ActBlockComment => {
                self.bubble();
                self.line((5.0, 9.0), (7.0, 4.0), 1.2, Color32::WHITE);
                self.line((8.5, 4.5), (10.5, 8.0), 1.0, Color32::WHITE);
                self.line((10.5, 4.5), (8.5, 8.0), 1.0, Color32::WHITE);
            }
            ActLineComment => {
                self.bubble();
                self.line((5.0, 9.0), (7.0, 4.0), 1.2, Color32::WHITE);
                self.line((8.5, 9.0), (10.5, 4.0), 1.2, Color32::WHITE);
            }
            ActRemoveComment => {
                self.bubble();
                self.line((10.0, 1.0), (15.0, 6.0), 1.8, RED);
                self.line((15.0, 1.0), (10.0, 6.0), 1.8, RED);
            }
            ActToolbox => {
                self.rect((1.5, 1.5), (14.5, 14.5), LIGHT, Some((1.0, BLUE)));
                self.rect((1.5, 1.5), (14.5, 4.0), BLUE, None);
                self.line((5.0, 1.5), (5.0, 14.5), 1.0, BLUE);
                self.line((7.0, 9.0), (12.5, 9.0), 1.4, INK);
                self.poly(&[(13.5, 9.0), (10.5, 6.5), (10.5, 11.5)], INK, None);
            }
            SpaceHorizontal => self.space(false),
            SpaceVertical => self.space(true),
            SwapColors => {
                self.rect((2.0, 2.0), (7.0, 7.0), INK, None);
                self.rect((2.0, 9.0), (7.0, 14.0), Color32::WHITE, Some((1.0, INK)));
                self.path(
                    &[(9.5, 4.5), (12.5, 4.5), (13.5, 6.0), (13.5, 10.0)],
                    false,
                    1.2,
                    INK,
                );
                self.poly(&[(11.5, 10.0), (15.5, 10.0), (13.5, 12.5)], INK, None);
                self.poly(&[(9.0, 2.5), (9.0, 6.5), (7.5, 4.5)], INK, None);
            }
        }
    }

    /// The selection arrow, moved by (dx, dy) and scaled about its tip.
    fn arrow(&self, dx: f32, dy: f32, k: f32, fill: Color32, line: Color32) {
        let t = |(x, y): P| (4.0 + (x - 4.0) * k + dx, 1.0 + (y - 1.0) * k + dy);
        let head = [(4.0, 1.0), (4.0, 12.8), (12.4, 9.6)].map(t);
        let tail = [(6.6, 10.6), (8.6, 9.9), (11.0, 14.5), (9.2, 15.2)].map(t);
        self.poly(&head, fill, None);
        self.poly(&tail, fill, None);
        let outline = [
            (4.0, 1.0),
            (4.0, 12.8),
            (6.7, 10.5),
            (9.2, 15.2),
            (11.0, 14.5),
            (8.6, 9.9),
            (12.4, 9.6),
        ]
        .map(t);
        self.path(&outline, true, 1.0, line);
    }

    /// Grid point (u, v), turned 90° (u down, v across) when `vertical`: one drawing serves
    /// a horizontal icon and its vertical twin.
    fn uv(vertical: bool, (u, v): P) -> P {
        if vertical { (v, u) } else { (u, v) }
    }

    /// Align: a guide line at the start, centre or end (`at` 0, 1, 2) of the u axis and two
    /// objects of different lengths against it. `vertical`: top, centre, bottom.
    fn align(&self, vertical: bool, at: u8) {
        let t = |p: P| Self::uv(vertical, p);
        let bars = [(11.0, 2.5, 6.5), (7.0, 9.5, 13.5)];
        for (len, v0, v1) in bars {
            let (u0, u1) = match at {
                0 => (3.0, 3.0 + len),
                1 => (8.0 - len / 2.0, 8.0 + len / 2.0),
                _ => (13.0 - len, 13.0),
            };
            self.rect(t((u0, v0)), t((u1, v1)), SOFT, Some((1.0, INK)));
        }
        let g = [1.5, 8.0, 14.5][usize::from(at.min(2))];
        self.line(t((g, 0.5)), t((g, 15.5)), 1.4, INK);
    }

    /// Distribute: three objects of different sizes along the u axis, a guide line through
    /// each one's start, centre or end. `vertical`: top, centre, bottom.
    fn distribute(&self, vertical: bool, at: u8) {
        let t = |p: P| Self::uv(vertical, p);
        let boxes = [
            (1.0, 5.0, 2.5, 7.5),
            (6.0, 9.0, 8.5, 13.5),
            (10.5, 15.0, 4.0, 9.5),
        ];
        for (u0, u1, v0, v1) in boxes {
            self.rect(t((u0, v0)), t((u1, v1)), SOFT, Some((0.9, INK)));
        }
        for (u0, u1, _, _) in boxes {
            let g = match at {
                0 => u0,
                1 => (u0 + u1) / 2.0,
                _ => u1,
            };
            self.line(t((g, 0.5)), t((g, 15.5)), 1.2, INK);
        }
    }

    /// Match size: two objects made the same length on the u axis (width; `vertical`:
    /// height), with the shared length marked.
    fn match_size(&self, vertical: bool) {
        let t = |p: P| Self::uv(vertical, p);
        self.rect(t((1.5, 1.5)), t((14.5, 4.5)), SOFT, Some((1.0, INK)));
        self.rect(t((1.5, 11.0)), t((14.5, 14.5)), SOFT, Some((1.0, INK)));
        self.arrow2(vertical, t((1.5, 7.8)), t((14.5, 7.8)));
    }

    /// Space evenly: three objects along the u axis with equal gaps, each gap marked.
    fn space(&self, vertical: bool) {
        let t = |p: P| Self::uv(vertical, p);
        for (u0, u1, v0, v1) in [
            (0.5, 2.5, 2.0, 14.0),
            (7.0, 9.0, 4.5, 11.5),
            (13.5, 15.5, 3.0, 13.0),
        ] {
            self.rect(t((u0, v0)), t((u1, v1)), SOFT, Some((0.9, INK)));
        }
        for (g0, g1) in [(2.5, 7.0), (9.0, 13.5)] {
            self.line(t((g0, 8.0)), t((g1, 8.0)), 1.0, INK);
            self.poly(
                &[t((g0, 8.0)), t((g0 + 1.8, 6.5)), t((g0 + 1.8, 9.5))],
                INK,
                None,
            );
            self.poly(
                &[t((g1, 8.0)), t((g1 - 1.8, 6.5)), t((g1 - 1.8, 9.5))],
                INK,
                None,
            );
        }
    }

    /// A shaded cube (top light, left mid, right dark) of half-width `h`, top face centred
    /// at `c`.
    fn cube(&self, c: P, h: f32) {
        let q = h / 2.0;
        let (top, l, r, b) = (
            (c.0, c.1 - q),
            (c.0 - h, c.1),
            (c.0 + h, c.1),
            (c.0, c.1 + q),
        );
        let d = h * 1.1;
        self.poly(&[top, r, b, l], LIGHT, Some((0.8, INK)));
        self.poly(
            &[l, b, (b.0, b.1 + d), (l.0, l.1 + d)],
            MID,
            Some((0.8, INK)),
        );
        self.poly(
            &[b, r, (r.0, r.1 + d), (b.0, b.1 + d)],
            DARK,
            Some((0.8, INK)),
        );
    }

    /// Paragraph alignment: five lines, long and short, against the left (0), centred (1),
    /// against the right (2) or justified (3, the last line short).
    fn text_lines(&self, how: u8) {
        for (k, y) in [2.5, 5.25, 8.0, 10.75, 13.5].into_iter().enumerate() {
            let full = 13.0;
            let len = match how {
                3 if k < 4 => full,
                3 => 7.0,
                _ if k % 2 == 0 => full,
                _ => 8.0,
            };
            let x0 = match how {
                1 => 8.0 - len / 2.0,
                2 => 14.5 - len,
                _ => 1.5,
            };
            self.line((x0, y), (x0 + len, y), 1.3, INK);
        }
    }

    /// A plus sign centred at `c` on a light disc ("new …" buttons).
    fn plus(&self, c: P) {
        self.circle(c, 3.6, LIGHT, None);
        self.line((c.0 - 2.6, c.1), (c.0 + 2.6, c.1), 1.6, INK);
        self.line((c.0, c.1 - 2.6), (c.0, c.1 + 2.6), 1.6, INK);
    }

    fn folder(&self, fill: Color32) {
        self.poly(
            &[(1.5, 3.5), (6.0, 3.5), (7.5, 5.0), (1.5, 5.0)],
            fill,
            Some((1.0, INK)),
        );
        self.rect((1.5, 5.0), (14.5, 13.0), fill, Some((1.0, INK)));
    }

    /// The movie clip symbol: a blue gear, radius `r`, centred at `c`.
    fn gear(&self, c: P, r: f32) {
        self.gear_colored(c, r, BLUE);
    }

    fn gear_colored(&self, c: P, r: f32, color: Color32) {
        for k in 0..8 {
            let a = std::f32::consts::FRAC_PI_4 * k as f32;
            let (sn, cs) = a.sin_cos();
            self.stick(
                (c.0 + 0.5 * r * cs, c.1 + 0.5 * r * sn),
                (c.0 + r * cs, c.1 + r * sn),
                0.38 * r,
                color,
                None,
            );
        }
        self.circle(c, 0.72 * r, color, None);
        self.circle(c, 0.3 * r, Color32::WHITE, None);
    }

    /// Scale: a double arrow across the u axis between two end bars.
    fn scale_arrow(&self, vertical: bool) {
        let t = |p: P| Self::uv(vertical, p);
        self.line(t((1.5, 4.0)), t((1.5, 12.0)), 1.2, INK);
        self.line(t((14.5, 4.0)), t((14.5, 12.0)), 1.2, INK);
        self.arrow2(vertical, t((3.0, 8.0)), t((13.0, 8.0)));
    }

    /// One chain link, centred at `c`, lying along the falling diagonal.
    fn link(&self, c: P) {
        let pts: Vec<P> = (0..24)
            .map(|k| {
                let a = std::f32::consts::TAU * k as f32 / 24.0;
                let (x, y) = (4.0 * a.cos(), 1.9 * a.sin());
                let r = std::f32::consts::FRAC_PI_4;
                (
                    c.0 + x * r.cos() + y * r.sin(),
                    c.1 - x * r.sin() + y * r.cos(),
                )
            })
            .collect();
        self.path(&pts, true, 1.5, INK);
    }

    /// Info's registration grid: nine cells, the top-left or the centre one dark.
    fn registration(&self, center: bool) {
        for (i, u) in [1.5, 6.25, 11.0].into_iter().enumerate() {
            for (j, v) in [1.5, 6.25, 11.0].into_iter().enumerate() {
                let on = if center {
                    i == 1 && j == 1
                } else {
                    i == 0 && j == 0
                };
                let fill = if on { INK } else { LIGHT };
                self.rect((u, v), (u + 3.5, v + 3.5), fill, Some((0.8, DARK)));
            }
        }
    }

    /// A double-headed arrow from `a` to `b` (along x, or y when `vertical`).
    fn arrow2(&self, vertical: bool, a: P, b: P) {
        self.line(a, b, 1.1, INK);
        let h = |p: P, d: f32| {
            if vertical {
                [p, (p.0 - 1.7, p.1 + d), (p.0 + 1.7, p.1 + d)]
            } else {
                [p, (p.0 + d, p.1 - 1.7), (p.0 + d, p.1 + 1.7)]
            }
        };
        let d = if vertical { b.1 - a.1 } else { b.0 - a.0 };
        let k = 2.3 * d.signum();
        self.poly(&h(a, k), INK, None);
        self.poly(&h(b, -k), INK, None);
    }

    fn dashed_box(&self, a: P, b: P) {
        let dash = |p: P, q: P| {
            let n = 6;
            for i in (0..n).step_by(2) {
                let f0 = i as f32 / n as f32;
                let f1 = (i + 1) as f32 / n as f32;
                self.line(
                    (p.0 + (q.0 - p.0) * f0, p.1 + (q.1 - p.1) * f0),
                    (p.0 + (q.0 - p.0) * f1, p.1 + (q.1 - p.1) * f1),
                    1.0,
                    INK,
                );
            }
        };
        dash(a, (b.0, a.1));
        dash((b.0, a.1), b);
        dash(b, (a.0, b.1));
        dash((a.0, b.1), a);
        for p in [a, (b.0, a.1), b, (a.0, b.1)] {
            self.rect((p.0 - 1.1, p.1 - 1.1), (p.0 + 1.1, p.1 + 1.1), INK, None);
        }
    }

    /// A pen nib pointing down.
    fn pen(&self, dx: f32, dy: f32, k: f32) {
        let t = |(x, y): P| (8.0 + (x - 8.0) * k + dx, 8.0 + (y - 8.0) * k + dy);
        self.poly(&[(8.0, 15.5), (5.0, 10.0), (11.0, 10.0)].map(t), INK, None);
        self.poly(
            &[
                (8.0, 1.0),
                (12.0, 5.5),
                (11.0, 10.5),
                (5.0, 10.5),
                (4.0, 5.5),
            ]
            .map(t),
            LIGHT,
            Some((1.1, INK)),
        );
        self.line(t((8.0, 7.0)), t((8.0, 15.0)), 0.9, LIGHT);
        self.circle(t((8.0, 6.3)), 1.1 * k, INK, None);
        self.rect(t((4.5, 10.5)), t((11.5, 12.0)), INK, None);
    }

    fn oval(&self) {
        let e = ellipse(8.0, 8.0, 6.3, 5.3, 32);
        self.poly(&e, MID, None);
        self.poly(&ellipse(7.0, 7.0, 4.8, 3.9, 24), LIGHT, None);
        self.path(&e, true, 1.2, INK);
    }

    /// A wand from the bottom right to a sparkle at the top left, as legacy 5.5's Magic Wand
    /// button; `dots` adds the Settings button's "…".
    fn magic_wand(&self, dots: bool) {
        let c = (5.0, 5.0);
        for k in 0..8 {
            let a = k as f32 * std::f32::consts::FRAC_PI_4;
            let r = if k % 2 == 0 { 4.2 } else { 3.0 };
            let (s, co) = a.sin_cos();
            let col = if k % 2 == 0 { DARK } else { MID };
            self.line(
                (c.0 + co * 1.2, c.1 + s * 1.2),
                (c.0 + co * r, c.1 + s * r),
                1.0,
                col,
            );
        }
        self.rect((4.0, 4.0), (6.0, 6.0), INK, None);
        self.line((6.5, 6.5), (14.0, 14.0), 1.8, INK);
        if dots {
            for x in [2.0, 4.5, 7.0] {
                self.rect((x - 0.8, 13.2), (x + 0.8, 14.8), DARK, None);
            }
        }
    }

    fn pencil(&self, dx: f32, dy: f32, k: f32) {
        let t = |(x, y): P| (8.0 + (x - 8.0) * k + dx, 8.0 + (y - 8.0) * k + dy);
        self.stick(
            t((5.0, 11.0)),
            t((12.0, 4.0)),
            3.2 * k,
            LIGHT,
            Some((1.0, INK)),
        );
        self.stick(
            t((12.0, 4.0)),
            t((13.6, 2.4)),
            3.2 * k,
            DARK,
            Some((1.0, INK)),
        );
        self.poly(
            &[(3.9, 9.9), (6.1, 12.1), (2.0, 14.0)].map(t),
            SOFT,
            Some((1.0, INK)),
        );
        self.poly(&[(2.0, 14.0), (2.8, 12.2), (3.8, 13.2)].map(t), INK, None);
        self.line(t((6.0, 10.9)), t((11.6, 5.3)), 0.6 * k, MID);
    }

    fn brush(&self, dx: f32, dy: f32, k: f32) {
        let t = |(x, y): P| (8.0 + (x - 8.0) * k + dx, 8.0 + (y - 8.0) * k + dy);
        self.stick(
            t((8.5, 7.5)),
            t((14.0, 2.0)),
            2.0 * k,
            SOFT,
            Some((0.9, INK)),
        );
        self.stick(t((6.8, 9.2)), t((8.6, 7.4)), 2.8 * k, MID, Some((0.9, INK)));
        self.poly(
            &[
                (5.4, 8.6),
                (7.4, 10.6),
                (5.0, 13.5),
                (2.0, 14.5),
                (3.0, 11.0),
            ]
            .map(t),
            INK,
            None,
        );
    }

    fn bucket(&self, dx: f32, dy: f32, k: f32) {
        let t = |(x, y): P| (8.0 + (x - 8.0) * k + dx, 8.0 + (y - 8.0) * k + dy);
        self.poly(
            &[(2.0, 7.0), (7.5, 2.5), (12.5, 8.0), (7.0, 12.5)].map(t),
            LIGHT,
            Some((1.1, INK)),
        );
        self.poly(
            &[(2.0, 7.0), (7.0, 12.5), (6.0, 13.5), (1.5, 9.0)].map(t),
            MID,
            Some((1.0, INK)),
        );
        self.poly(
            &[(12.5, 8.0), (14.5, 9.5), (15.0, 14.5), (12.8, 11.4)].map(t),
            INK,
            None,
        );
        self.path(
            &[(4.5, 5.0), (6.0, 1.5), (8.5, 1.5), (10.0, 4.0)].map(t),
            false,
            0.9,
            INK,
        );
    }

    fn bone(&self) {
        self.stick((5.0, 11.0), (11.0, 5.0), 2.6, LIGHT, Some((1.0, INK)));
        for c in [(3.0, 11.5), (4.5, 13.0), (11.5, 3.0), (13.0, 4.5)] {
            self.circle(c, 1.9, LIGHT, Some((1.0, INK)));
        }
        self.stick((5.0, 11.0), (11.0, 5.0), 1.6, LIGHT, None);
        self.circle((3.75, 12.25), 1.3, LIGHT, None);
        self.circle((12.25, 3.75), 1.3, LIGHT, None);
    }

    fn hand(&self) {
        for (x, top) in [(5.0, 3.5), (7.3, 2.0), (9.6, 2.3), (11.9, 4.0)] {
            self.stick((x, 9.0), (x, top), 2.1, LIGHT, Some((0.9, INK)));
            self.circle((x, top), 1.05, LIGHT, Some((0.9, INK)));
            self.stick((x, 9.5), (x, top), 1.2, LIGHT, None);
        }
        self.stick((4.6, 10.8), (2.0, 8.0), 2.1, LIGHT, Some((0.9, INK)));
        self.circle((2.0, 8.0), 1.05, LIGHT, Some((0.9, INK)));
        self.poly(
            &[
                (3.9, 8.0),
                (13.0, 8.0),
                (12.5, 12.5),
                (10.5, 15.0),
                (6.0, 15.0),
                (3.9, 12.0),
            ],
            LIGHT,
            None,
        );
        self.path(
            &[
                (3.9, 9.5),
                (3.9, 12.0),
                (6.0, 15.0),
                (10.5, 15.0),
                (12.5, 12.5),
                (13.0, 7.5),
            ],
            false,
            0.9,
            INK,
        );
    }
}

/// A square of half-side `h` centred at `c`, turned `deg` degrees.
fn rotated_square(c: P, h: f32, deg: f32) -> Vec<P> {
    let (sn, cs) = deg.to_radians().sin_cos();
    [(-h, -h), (h, -h), (h, h), (-h, h)]
        .into_iter()
        .map(|(x, y)| (c.0 + x * cs - y * sn, c.1 + x * sn + y * cs))
        .collect()
}

fn ellipse(cx: f32, cy: f32, rx: f32, ry: f32, n: usize) -> Vec<P> {
    (0..n)
        .map(|k| {
            let a = std::f32::consts::TAU * k as f32 / n as f32;
            (cx + rx * a.cos(), cy + ry * a.sin())
        })
        .collect()
}

fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Color32::from_rgba_unmultiplied(
        m(a.r(), b.r()),
        m(a.g(), b.g()),
        m(a.b(), b.b()),
        m(a.a(), b.a()),
    )
}

/// A Tools-panel style icon button: sunken when `selected`, a small triangle in the corner
/// when the tool has a group (`flyout`). The icon is 18 px on a 26 × 24 button at 100%.
pub fn button(
    ui: &mut egui::Ui,
    icon: Icon,
    selected: bool,
    enabled: bool,
    flyout: bool,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(26.0, 24.0), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let r = rect.shrink(1.0);
        if selected {
            p.rect(
                r,
                2.0,
                crate::theme::Palette::current().pressed,
                Stroke::new(1.0, crate::theme::Palette::current().pressed_line),
                egui::StrokeKind::Inside,
            );
        } else if resp.hovered() && enabled {
            p.rect(
                r,
                2.0,
                crate::theme::Palette::current().hover,
                Stroke::new(1.0, crate::theme::Palette::current().hover_line),
                egui::StrokeKind::Inside,
            );
        }
        paint(
            p,
            Rect::from_center_size(rect.center(), egui::vec2(18.0, 18.0)),
            icon,
            enabled,
        );
        if flyout {
            let c = rect.right_bottom() + egui::vec2(-3.0, -3.0);
            p.add(PathShape::convex_polygon(
                vec![c, c + egui::vec2(-4.0, 0.0), c + egui::vec2(0.0, -4.0)],
                crate::theme::adapt(INK),
                PathStroke::NONE,
            ));
        }
    }
    resp
}

/// An icon used as a field's label (16 px), with a tooltip.
pub fn glyph(ui: &mut egui::Ui, icon: Icon, tip: &str) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
    paint(ui.painter(), r, icon, ui.is_enabled());
    resp.on_hover_text(tip)
}

/// A small icon button (20 × 20, icon 14 px) for panel rows.
pub fn small_button(
    ui: &mut egui::Ui,
    icon: Icon,
    selected: bool,
    enabled: bool,
) -> egui::Response {
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(20.0, 20.0), sense);
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        if selected {
            p.rect(
                rect,
                2.0,
                crate::theme::Palette::current().pressed,
                Stroke::new(1.0, crate::theme::Palette::current().pressed_line),
                egui::StrokeKind::Inside,
            );
        } else if resp.hovered() && enabled {
            p.rect(
                rect,
                2.0,
                crate::theme::Palette::current().hover,
                Stroke::new(1.0, crate::theme::Palette::current().hover_line),
                egui::StrokeKind::Inside,
            );
        }
        paint(
            p,
            Rect::from_center_size(rect.center(), egui::vec2(14.0, 14.0)),
            icon,
            enabled,
        );
    }
    resp
}

/// Every icon, in declaration order (for the icon gallery, `SPLASHCRAFT_SHOT_ICONS`).
pub const ALL: &[Icon] = &[
    Icon::Selection,
    Icon::Subselection,
    Icon::FreeTransform,
    Icon::GradientTransform,
    Icon::Rotation3D,
    Icon::Translation3D,
    Icon::Lasso,
    Icon::Pen,
    Icon::AddAnchor,
    Icon::DeleteAnchor,
    Icon::ConvertAnchor,
    Icon::Text,
    Icon::Line,
    Icon::Rectangle,
    Icon::Oval,
    Icon::RectanglePrimitive,
    Icon::OvalPrimitive,
    Icon::PolyStar,
    Icon::Pencil,
    Icon::Brush,
    Icon::SprayBrush,
    Icon::Deco,
    Icon::Bone,
    Icon::Bind,
    Icon::PaintBucket,
    Icon::InkBottle,
    Icon::Eyedropper,
    Icon::Eraser,
    Icon::Hand,
    Icon::Zoom,
    Icon::ZoomEnlarge,
    Icon::ZoomReduce,
    Icon::ObjectDrawing,
    Icon::Snap,
    Icon::Straighten,
    Icon::Smooth,
    Icon::Ink,
    Icon::Distort,
    Icon::Faucet,
    Icon::LockFill,
    Icon::GapNone,
    Icon::GapSmall,
    Icon::GapMedium,
    Icon::GapLarge,
    Icon::LassoPolygon,
    Icon::MagicWand,
    Icon::MagicWandSettings,
    Icon::Envelope,
    Icon::RotateSkew,
    Icon::ScaleOnly,
    Icon::StrokeColor,
    Icon::FillColor,
    Icon::BlackWhite,
    Icon::SwapColors,
    Icon::AlignLeft,
    Icon::AlignHCenter,
    Icon::AlignRight,
    Icon::AlignTop,
    Icon::AlignVCenter,
    Icon::AlignBottom,
    Icon::DistributeTop,
    Icon::DistributeVCenter,
    Icon::DistributeBottom,
    Icon::DistributeLeft,
    Icon::DistributeHCenter,
    Icon::DistributeRight,
    Icon::MatchWidth,
    Icon::MatchHeight,
    Icon::MatchBoth,
    Icon::SpaceVertical,
    Icon::SpaceHorizontal,
    Icon::ScaleWidth,
    Icon::ScaleHeight,
    Icon::ConstrainOn,
    Icon::ConstrainOff,
    Icon::ResetScale,
    Icon::Rotate,
    Icon::SkewH,
    Icon::SkewV,
    Icon::DuplicateTransform,
    Icon::RemoveTransform,
    Icon::RegistrationCorner,
    Icon::RegistrationCenter,
    Icon::Crosshair,
    Icon::NewLayer,
    Icon::NewFolder,
    Icon::Trash,
    Icon::Rewind,
    Icon::StepBack,
    Icon::Play,
    Icon::Pause,
    Icon::StepForward,
    Icon::GoToEnd,
    Icon::CenterFrame,
    Icon::Loop,
    Icon::OnionSkin,
    Icon::OnionOutlines,
    Icon::EditMultiple,
    Icon::OnionMarkers,
    Icon::Eye,
    Icon::Padlock,
    Icon::Hidden,
    Icon::OutlineBox,
    Icon::NewSymbol,
    Icon::Properties,
    Icon::LibMovieClip,
    Icon::LibGraphic,
    Icon::LibButton,
    Icon::LibBitmap,
    Icon::LibSound,
    Icon::LibVideo,
    Icon::LibFont,
    Icon::LibFolder,
    Icon::KindShape,
    Icon::KindMixed,
    Icon::KindFrame,
    Icon::PanelProperties,
    Icon::PanelLibrary,
    Icon::PanelHistory,
    Icon::PanelColor,
    Icon::PanelSwatches,
    Icon::PanelAlign,
    Icon::PanelInfo,
    Icon::PanelTransform,
    Icon::PanelScene,
    Icon::PanelAccessibility,
    Icon::PanelMovieExplorer,
    Icon::PanelComponents,
    Icon::PanelComponentInspector,
    Icon::PanelCodeSnippets,
    Icon::PanelStrings,
    Icon::PanelMotionPresets,
    Icon::PanelActions,
    Icon::ActAdd,
    Icon::ActFind,
    Icon::ActTarget,
    Icon::ActCheck,
    Icon::ActFormat,
    Icon::ActHint,
    Icon::ActDebug,
    Icon::ActCollapseBraces,
    Icon::ActCollapseSelection,
    Icon::ActExpandAll,
    Icon::ActBlockComment,
    Icon::ActLineComment,
    Icon::ActRemoveComment,
    Icon::ActToolbox,
    Icon::TextAlignLeft,
    Icon::TextAlignCenter,
    Icon::TextAlignRight,
    Icon::TextJustify,
    Icon::TextIndent,
    Icon::LineSpacing,
    Icon::MarginLeft,
    Icon::MarginRight,
    Icon::TextSelectable,
    Icon::TextHtml,
    Icon::TextBorder,
    Icon::FilterPresets,
    Icon::Clipboard,
    Icon::KeyPrev,
    Icon::KeyNext,
    Icon::KeyAdd,
    Icon::KeyRemove,
    Icon::Minus,
    Icon::Plus,
    Icon::AddNested,
    Icon::TweenWarning,
    Icon::PanelMenu,
    Icon::Close,
    Icon::NoColor,
    Icon::ColorWheel,
    Icon::GradientSwatch,
    Icon::Settings,
    Icon::Wrench,
    Icon::ArrowUp,
    Icon::ArrowDown,
    Icon::ArrowLeft,
    Icon::ArrowRight,
    Icon::FolderUp,
    Icon::Document,
    Icon::Swc,
    Icon::CueImport,
    Icon::CueExport,
    Icon::PanelProject,
    Icon::ProjNewFile,
    Icon::ProjNewClass,
    Icon::ProjPin,
    Icon::ProjFla,
    Icon::ProjDefaultFla,
];

/// A window showing every icon at 16, 24 and 32 px with its name (development aid).
pub fn gallery(ctx: &egui::Context) {
    egui::Window::new("Icons")
        .fixed_pos([10.0, 30.0])
        .show(ctx, |ui| {
            egui::Grid::new("icon-gallery")
                .spacing([10.0, 6.0])
                .show(ui, |ui| {
                    // `SPLASHCRAFT_SHOT_ICONS=a..b`: only icons a to b - 1.
                    let range = std::env::var("SPLASHCRAFT_SHOT_ICONS")
                        .ok()
                        .and_then(|v| {
                            let (a, b) = v.split_once("..")?;
                            Some(a.parse::<usize>().ok()?..b.parse::<usize>().ok()?)
                        })
                        .unwrap_or(0..ALL.len());
                    let shown = ALL.iter().enumerate().filter(|(k, _)| range.contains(k));
                    for (k, (_, &icon)) in shown.enumerate() {
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                for size in [16.0, 24.0, 32.0] {
                                    let (r, _) = ui.allocate_exact_size(
                                        egui::vec2(size, 32.0),
                                        egui::Sense::hover(),
                                    );
                                    paint(
                                        ui.painter(),
                                        Rect::from_center_size(r.center(), egui::vec2(size, size)),
                                        icon,
                                        true,
                                    );
                                }
                            });
                            ui.label(egui::RichText::new(format!("{icon:?}")).size(9.0));
                        });
                        if k % 14 == 13 {
                            ui.end_row();
                        }
                    }
                });
        });
}

/// A 3 × 3 registration grid (legacy 5.5's Convert to Symbol): the chosen cell dark; returns the
/// cell clicked, as (column, row).
pub fn registration_grid(ui: &mut egui::Ui, chosen: (u8, u8)) -> Option<(u8, u8)> {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(24.0, 24.0), egui::Sense::click());
    let cell = rect.width() / 3.0;
    let p = ui.painter();
    for row in 0..3u8 {
        for col in 0..3u8 {
            let r = Rect::from_min_size(
                rect.min + egui::vec2(f32::from(col) * cell, f32::from(row) * cell),
                egui::vec2(cell, cell),
            )
            .shrink(1.0);
            let fill = if (col, row) == chosen {
                crate::theme::adapt(INK)
            } else {
                crate::theme::adapt(LIGHT)
            };
            p.rect(
                r,
                0.0,
                fill,
                Stroke::new(1.0, crate::theme::adapt(DARK)),
                egui::StrokeKind::Inside,
            );
        }
    }
    let pos = resp.interact_pointer_pos().filter(|_| resp.clicked())?;
    let col = (((pos.x - rect.left()) / cell) as u8).min(2);
    let row = (((pos.y - rect.top()) / cell) as u8).min(2);
    Some((col, row))
}

/// A small icon button that opens a menu (as egui's `menu_button`, with a painted icon):
/// returns the button's response.
pub fn menu_button<R>(
    ui: &mut egui::Ui,
    icon: Icon,
    tip: &str,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::Response {
    let r = small_button(ui, icon, false, true).on_hover_text(tip);
    egui::Popup::menu(&r).show(add_contents);
    r
}

#[cfg(test)]
mod tests {
    /// Every literal polygon passed to `poly` is convex and doesn't cross itself: egui fills
    /// convex polygons only, and outlining one that crosses itself makes sharp-corner
    /// spikes (a pencil tip once drew a line across the whole window).
    /// The gallery's list has every icon (it is written out by hand).
    #[test]
    fn all_lists_every_icon() {
        let src = include_str!("icons.rs");
        let start = src.find("pub enum Icon {").unwrap();
        let body = &src[start..start + src[start..].find("\n}").unwrap()];
        let variants = body
            .lines()
            .map(str::trim)
            .filter(|l| {
                l.ends_with(',') && l.chars().next().is_some_and(|c| c.is_ascii_uppercase())
            })
            .count();
        assert_eq!(super::ALL.len(), variants);
        let unique: std::collections::HashSet<_> = super::ALL.iter().collect();
        assert_eq!(unique.len(), super::ALL.len());
    }

    #[test]
    fn literal_polygons_are_convex() {
        let src = include_str!("icons.rs");
        let mut checked = 0;
        for (at, _) in src.match_indices("self.poly(") {
            let rest = &src[at..];
            let Some(open) = rest.find("&[") else {
                continue;
            };
            // Only literal point lists: `&[(` right after `self.poly(`.
            if !rest[open + 2..].trim_start().starts_with('(') || open > 40 {
                continue;
            }
            let close = rest[open..].find(']').unwrap() + open;
            // Pure number pairs only (points computed from expressions are skipped).
            let list = &rest[open + 2..close];
            if list.chars().any(|c| c.is_ascii_alphabetic()) {
                continue;
            }
            let Ok(nums) = list
                .split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))
                .filter(|t| !t.is_empty())
                .map(str::parse::<f32>)
                .collect::<Result<Vec<f32>, _>>()
            else {
                continue;
            };
            if !nums.len().is_multiple_of(2) || nums.len() < 8 {
                continue;
            }
            let pts: Vec<(f32, f32)> = nums.chunks(2).map(|c| (c[0], c[1])).collect();
            let n = pts.len();
            let mut signs = (false, false);
            for i in 0..n {
                let (a, b, c) = (pts[i], pts[(i + 1) % n], pts[(i + 2) % n]);
                let cross = (b.0 - a.0) * (c.1 - b.1) - (b.1 - a.1) * (c.0 - b.0);
                if cross > 1e-6 {
                    signs.0 = true;
                } else if cross < -1e-6 {
                    signs.1 = true;
                }
            }
            assert!(!(signs.0 && signs.1), "not convex: {pts:?}");
            checked += 1;
        }
        assert!(checked >= 15, "{checked} polygons checked");
    }
}
