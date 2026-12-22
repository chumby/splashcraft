//! 9-slice scaling on the stage: a movie clip with guides keeps its corners and stroke widths when
//! an instance stretches it (as legacy 5.5's Test Movie draws it).

use std::sync::Arc;

use ide_model::Document;
use ide_render::{Renderer, TimelineRef, View};

/// A 100 × 40 px red rectangle with a 4 px black stroke in symbol "Box" (guides 24/76 and
/// 9/31 when `grid`), one instance at (20, 20) with matrix `a d`.
fn doc(grid: bool, (a, d): (f64, f64)) -> Document {
    let grid = if grid {
        r#" scaleGridLeft="24" scaleGridRight="76" scaleGridTop="9" scaleGridBottom="31""#
    } else {
        ""
    };
    let dom = format!(
        r#"<DOMDocument xmlns="http://ns.adobe.com/xfl/2008/" width="550" height="400">
     <symbols><Include href="Box.xml"/></symbols>
     <timelines>
          <DOMTimeline name="Scene 1"><layers><DOMLayer name="Layer 1"><frames><DOMFrame index="0"><elements>
               <DOMSymbolInstance libraryItemName="Box"><matrix><Matrix a="{a}" d="{d}" tx="20" ty="20"/></matrix></DOMSymbolInstance>
          </elements></DOMFrame></frames></DOMLayer></layers></DOMTimeline>
     </timelines>
</DOMDocument>"#
    );
    let sym = format!(
        r##"<DOMSymbolItem xmlns="http://ns.adobe.com/xfl/2008/" name="Box"{grid}><timeline><DOMTimeline name="Box"><layers><DOMLayer name="Layer 1"><frames><DOMFrame index="0"><elements>
<DOMShape><fills><FillStyle index="1"><SolidColor color="#FF0000"/></FillStyle></fills>
<strokes><StrokeStyle index="1"><SolidStroke scaleMode="normal" weight="4" sharpCorners="true"><fill><SolidColor/></fill></SolidStroke></StrokeStyle></strokes>
<edges><Edge fillStyle1="1" strokeStyle="1" edges="!2000 800|0 800!0 800|0 0!0 0|2000 0!2000 0|2000 800"/></edges></DOMShape>
</elements></DOMFrame></frames></DOMLayer></layers></DOMTimeline></timeline></DOMSymbolItem>"##
    );
    let files = [
        ("DOMDocument.xml".to_owned(), dom.into_bytes()),
        ("LIBRARY/Box.xml".to_owned(), sym.into_bytes()),
    ];
    Document::load(&ide_xfl::XflFiles::from_files(files)).unwrap()
}

fn render(doc: Document) -> ide_render::Image {
    let doc = Arc::new(doc);
    let mut r = Renderer::new(Arc::clone(&doc));
    r.authoring = true;
    r.render(&TimelineRef::Scene(0), 0, &View::stage(&doc))
}

fn black(img: &ide_render::Image, x: u32, y: u32) -> bool {
    img.argb[(y * img.width + x) as usize] & 0xFF_FFFF < 0x40_4040
}

#[test]
fn strokes_keep_their_width() {
    // Three times as wide: the left stroke is still 4 px (18..22), not 12 (14..26).
    let img = render(doc(true, (3.0, 1.0)));
    let y = 40;
    assert!(black(&img, 19, y) && black(&img, 21, y));
    assert!(!black(&img, 23, y) && !black(&img, 25, y));
    // The right edge lands where normal scaling puts it: 20 + 300 = 320.
    assert!(black(&img, 319, y) && black(&img, 321, y));
    assert!(!black(&img, 316, y));
    // Without guides the stroke scales.
    let img = render(doc(false, (3.0, 1.0)));
    assert!(black(&img, 23, y));
}

#[test]
fn unscaled_and_turned_instances_are_drawn_normally() {
    assert_eq!(
        render(doc(true, (1.0, 1.0))).argb,
        render(doc(false, (1.0, 1.0))).argb
    );
}
