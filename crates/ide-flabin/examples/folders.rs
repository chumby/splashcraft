//! Checks each binary FLA's library folders: prints file, Contents version, folders, items
//! in folders, and the items and folders whose parent isn't a folder read (development aid;
//! all should be 0).
use ide_flabin::contents::ItemId;
use std::collections::HashSet;

fn main() {
    for p in std::env::args().skip(1) {
        let Ok(b) = std::fs::read(&p) else { continue };
        let Ok(c) = ide_flabin::read_streams(&b) else {
            continue;
        };
        let Some(s) = c.streams.iter().find(|s| s.path == "Contents") else {
            continue;
        };
        match ide_flabin::contents::read(&s.data) {
            Ok(ct) => {
                let ids: HashSet<ItemId> = ct.folders.iter().map(|f| f.id).collect();
                let parents = ct
                    .symbols
                    .iter()
                    .map(|s| s.parent)
                    .chain(ct.media.iter().map(|m| m.parent));
                let (mut inside, mut lost) = (0, 0);
                for q in parents {
                    if q != ItemId::NONE {
                        inside += 1;
                        if !ids.contains(&q) {
                            lost += 1;
                        }
                    }
                }
                let lost_f = ct
                    .folders
                    .iter()
                    .filter(|f| f.parent != ItemId::NONE && !ids.contains(&f.parent))
                    .count();
                println!(
                    "{p}\t{:#x}\t{}\t{inside}\t{lost}\t{lost_f}",
                    ct.version,
                    ct.folders.len()
                );
            }
            Err(e) => println!("{p}\tERR\t{e}"),
        }
    }
}
