//! View ▸ Preview Mode ▸ Outlines on the authoring stage: every layer drawn as unsmoothed hairlines
//! in its outline colour, the stage still white.

use std::sync::Arc;

use ide_model::Document;
use ide_render::{Renderer, TimelineRef, View};

/// A red 100 × 40 px rectangle at (20, 20) with a 4 px black stroke on a layer whose
/// outline colour is #4FFF4F.
fn doc() -> Document {
    let dom = r##"<DOMDocument xmlns="http://ns.adobe.com/xfl/2008/" width="200" height="100">
     <timelines>
          <DOMTimeline name="Scene 1"><layers><DOMLayer name="Layer 1" color="#4FFF4F"><frames><DOMFrame index="0"><elements>
<DOMShape><fills><FillStyle index="1"><SolidColor color="#FF0000"/></FillStyle></fills>
<strokes><StrokeStyle index="1"><SolidStroke weight="4"><fill><SolidColor/></fill></SolidStroke></StrokeStyle></strokes>
<edges><Edge fillStyle1="1" strokeStyle="1" edges="!2400 1200|400 1200!400 1200|400 400!400 400|2400 400!2400 400|2400 1200"/></edges></DOMShape>
          </elements></DOMFrame></frames></DOMLayer></layers></DOMTimeline>
     </timelines>
</DOMDocument>"##;
    let files = [("DOMDocument.xml".to_owned(), dom.as_bytes().to_vec())];
    Document::load(&ide_xfl::XflFiles::from_files(files)).unwrap()
}

fn render(outlines: bool, aa_n: i32) -> ide_render::Image {
    let doc = Arc::new(doc());
    let mut r = Renderer::new(Arc::clone(&doc));
    r.authoring = true;
    r.outlines = outlines;
    let view = View {
        aa_n,
        ..View::stage(&doc)
    };
    r.render(&TimelineRef::Scene(0), 0, &view)
}

fn px(img: &ide_render::Image, x: u32, y: u32) -> u32 {
    img.argb[(y * img.width + x) as usize] & 0xFF_FFFF
}

#[test]
fn outlines_are_hairlines_in_the_layer_colour() {
    let img = render(true, 1);
    // Inside the rectangle and on its stroke's outer side: the white stage.
    assert_eq!(px(&img, 70, 40), 0xFF_FFFF);
    assert_eq!(px(&img, 18, 40), 0xFF_FFFF);
    // The edge itself: exactly the layer colour, one pixel wide.
    let row: Vec<u32> = (15..25).map(|x| px(&img, x, 40)).collect();
    assert_eq!(
        row.iter().filter(|&&c| c == 0x4F_FF4F).count(),
        1,
        "{row:x?}"
    );
    assert!(
        row.iter().all(|&c| c == 0x4F_FF4F || c == 0xFF_FFFF),
        "{row:x?}"
    );
}

#[test]
fn without_outlines_the_shape_is_filled() {
    let img = render(false, 4);
    assert_eq!(px(&img, 70, 40), 0xFF_0000);
    assert_eq!(px(&img, 20, 40), 0);
}
