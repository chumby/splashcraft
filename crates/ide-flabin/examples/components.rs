//! Prints each binary FLA's component symbols: name, flag, required Player and ActionScript
//! versions, edit frame, parameters, live preview and custom UI files (development aid).
fn main() {
    for p in std::env::args().skip(1) {
        let Ok(b) = std::fs::read(&p) else { continue };
        let Ok(c) = ide_flabin::read_streams(&b) else {
            continue;
        };
        let Some(s) = c.streams.iter().find(|s| s.path == "Contents") else {
            continue;
        };
        let Ok(ct) = ide_flabin::contents::read(&s.data) else {
            continue;
        };
        for s in &ct.symbols {
            if s.component
                || !s.parameters.is_empty()
                || s.live_preview.is_some()
                || s.custom_ui.is_some()
            {
                println!(
                    "{p}\t{}\t{}\t{:?}\t{}\t{}\t{:?}\t{:?}",
                    s.name,
                    s.component,
                    s.required,
                    s.last_unique_id,
                    s.parameters.len(),
                    s.live_preview.as_ref().map(|e| (&e.file, e.swf.len())),
                    s.custom_ui.as_ref().map(|e| (&e.file, e.swf.len())),
                );
            }
        }
    }
}
