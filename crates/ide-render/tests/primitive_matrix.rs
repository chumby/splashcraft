//! A scaled primitive keeps its stroke width on the stage, as legacy 5.5 draws it after Free
//! Transform or a Properties W/H.

use std::sync::Arc;

use ide_model::Document;
use ide_render::{Renderer, TimelineRef, View};

/// A 100 × 70 oval primitive at (250, 150), 8 px black stroke, matrix `a` (scaled about
/// its centre, x 300).
fn render(a: f64) -> ide_render::Image {
    let tx = 300.0 - 300.0 * a;
    let dom = format!(
        r##"<DOMDocument xmlns="http://ns.adobe.com/xfl/2008/" width="550" height="400">
     <timelines>
          <DOMTimeline name="Scene 1"><layers><DOMLayer name="Layer 1"><frames><DOMFrame index="0"><elements>
               <DOMOvalObject objectWidth="100" objectHeight="70" x="250" y="150" endAngle="0"><matrix><Matrix a="{a}" tx="{tx}"/></matrix>
               <fill><SolidColor color="#FF0000"/></fill>
               <stroke><SolidStroke scaleMode="normal" weight="8"><fill><SolidColor/></fill></SolidStroke></stroke></DOMOvalObject>
          </elements></DOMFrame></frames></DOMLayer></layers></DOMTimeline>
     </timelines>
</DOMDocument>"##
    );
    let files = [("DOMDocument.xml".to_owned(), dom.into_bytes())];
    let doc = Arc::new(Document::load(&ide_xfl::XflFiles::from_files(files)).unwrap());
    let mut r = Renderer::new(Arc::clone(&doc));
    r.authoring = true;
    r.render(&TimelineRef::Scene(0), 0, &View::stage(&doc))
}

fn black(img: &ide_render::Image, x: u32, y: u32) -> bool {
    img.argb[(y * img.width + x) as usize] & 0xFF_FFFF < 0x40_4040
}

#[test]
fn stroke_keeps_its_width() {
    // Twice as wide (200..400): the left stroke is 8 px (196..204), not 16 (192..208).
    let img = render(2.0);
    let y = 185;
    assert!(black(&img, 197, y) && black(&img, 203, y));
    assert!(!black(&img, 194, y) && !black(&img, 206, y));
    assert!(black(&img, 397, y) && !black(&img, 406, y));
}
