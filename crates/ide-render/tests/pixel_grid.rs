//! Snap to Pixels' pixel grid at 400%: a #949494 line every stage pixel (every 4 screen pixels), on
//! the stage only, under the artwork.

use std::sync::Arc;

use ide_model::Document;
use ide_render::{Renderer, Rgba, TimelineRef, View};

/// A red 10 × 10 px square at (10, 0) on a 20 × 10 stage.
fn doc() -> Document {
    let dom = r##"<DOMDocument xmlns="http://ns.adobe.com/xfl/2008/" width="20" height="10">
     <timelines>
          <DOMTimeline name="Scene 1"><layers><DOMLayer name="Layer 1"><frames><DOMFrame index="0"><elements>
<DOMShape><fills><FillStyle index="1"><SolidColor color="#FF0000"/></FillStyle></fills>
<edges><Edge fillStyle1="1" edges="!400 200|200 200!200 200|200 0!200 0|400 0!400 0|400 200"/></edges></DOMShape>
          </elements></DOMFrame></frames></DOMLayer></layers></DOMTimeline>
     </timelines>
</DOMDocument>"##;
    let files = [("DOMDocument.xml".to_owned(), dom.as_bytes().to_vec())];
    Document::load(&ide_xfl::XflFiles::from_files(files)).unwrap()
}

#[test]
fn pixel_grid_under_the_artwork() {
    let doc = Arc::new(doc());
    let mut r = Renderer::new(Arc::clone(&doc));
    r.authoring = true;
    let grey = Rgba {
        r: 0x94,
        g: 0x94,
        b: 0x94,
        a: 255,
    };
    let view = View {
        width: 100,
        height: 60,
        zoom: 4.0,
        background: Rgba {
            r: 0xD6,
            g: 0xD6,
            b: 0xD6,
            a: 255,
        },
        stage: Some((
            20.0,
            10.0,
            Rgba {
                r: 255,
                g: 255,
                b: 255,
                a: 255,
            },
        )),
        pixel_grid: Some(grey),
        ..View::stage(&doc)
    };
    let img = r.render(&TimelineRef::Scene(0), 0, &view);
    let px = |x: u32, y: u32| img.argb[(y * img.width + x) as usize] & 0xFF_FFFF;
    // Lines every 4 screen pixels on the white part of the stage.
    assert_eq!(px(4, 2), 0x949494);
    assert_eq!(px(8, 2), 0x949494);
    assert_eq!(px(6, 2), 0xFFFFFF);
    assert_eq!(px(6, 6), 0xFFFFFF);
    // Under the red square.
    assert_eq!(px(48, 6), 0xFF0000);
    // Not on the pasteboard.
    assert_eq!(px(4, 50), 0xD6D6D6);
    assert_eq!(px(90, 50), 0xD6D6D6);
}
