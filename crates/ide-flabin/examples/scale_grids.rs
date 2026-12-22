//! Prints each binary FLA symbol's 9-slice guides and the rest of its record's last run
//! (development aid; compare with the published SWFs' DefineScalingGrid tags).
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
        for pg in &ct.symbols {
            let rest = pg.tail.get(20..).unwrap_or_default();
            let odd = pg
                .tail
                .get(..4)
                .is_some_and(|f| f != [0, 0, 0, 0] && f != [1, 0, 0, 0])
                || rest.iter().any(|&x| x != 0);
            if pg.scale_grid().is_some() || odd {
                println!(
                    "{p}\t{}\t{}\t{:?}\t{:02x?}",
                    pg.name,
                    pg.kind,
                    pg.scale_grid(),
                    pg.tail
                );
            }
        }
    }
}
