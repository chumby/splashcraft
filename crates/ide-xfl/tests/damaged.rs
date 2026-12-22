//! Damaged files: what can be read of them is, and nothing hangs or runs out of memory.

use ide_xfl::{XflFiles, video, xml};

/// A package with three files that don't compress away.
fn package() -> (XflFiles, Vec<u8>) {
    let noise = |seed: u32| -> Vec<u8> {
        let mut x = seed;
        (0..4000)
            .map(|_| {
                x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                b"abcdefghijklmnop"[(x >> 28) as usize]
            })
            .collect()
    };
    let x = XflFiles::from_files([
        ("a.txt".to_owned(), noise(1)),
        ("b.txt".to_owned(), noise(2)),
        ("c.txt".to_owned(), noise(3)),
    ]);
    let z = x.to_zip(Default::default());
    (x, z)
}

fn find(b: &[u8], what: &[u8]) -> usize {
    b.windows(what.len()).position(|w| w == what).unwrap()
}

fn names(x: &XflFiles) -> Vec<&str> {
    x.paths().collect()
}

#[test]
fn whole_file_is_not_damaged() {
    let (x, z) = package();
    let r = XflFiles::from_zip(&z).unwrap();
    assert!(!r.damaged && r.warnings.is_empty() && r.files == x.files);
}

#[test]
fn a_damaged_entry_is_left_out() {
    let (x, mut z) = package();
    let at = find(&z, b"b.txt") + 5;
    // Deflate block type 3 doesn't exist.
    z[at] = 0xff;
    let r = XflFiles::from_zip(&z).unwrap();
    assert!(r.damaged);
    assert_eq!(names(&r), ["a.txt", "c.txt"]);
    assert_eq!(r.files["c.txt"], x.files["c.txt"]);
    assert!(
        r.warnings.iter().any(|w| w.starts_with("b.txt: ")),
        "{:?}",
        r.warnings
    );
}

#[test]
fn a_wrong_checksum_is_told() {
    let (x, mut z) = package();
    let central = find(&z, b"PK\x01\x02");
    z[central + 16] ^= 1;
    let r = XflFiles::from_zip(&z).unwrap();
    assert!(r.damaged && r.files == x.files);
    assert_eq!(r.warnings.len(), 1);
}

#[test]
fn a_file_cut_short_keeps_what_is_whole() {
    let (x, z) = package();
    // Within c.txt's data, within its header, and within the list of contents.
    let c = find(&z, b"c.txt");
    for (cut, whole) in [(c + 100, 2), (c + 2, 2), (find(&z, b"PK\x01\x02") + 60, 3)] {
        let r = XflFiles::from_zip(&z[..cut]).unwrap();
        assert!(r.damaged, "{cut}");
        assert_eq!(r.files.len(), whole, "{cut}");
        assert!(r.files.iter().all(|(k, v)| x.files[k] == *v));
    }
    // Any cut or single wrong byte: no panic.
    for i in 0..z.len() {
        let _ = XflFiles::from_zip(&z[..i]);
        if i % 7 == 0 {
            let mut w = z.clone();
            w[i] ^= 0x55;
            let _ = XflFiles::from_zip(&w);
        }
    }
}

#[test]
fn nesting_has_a_limit() {
    let deep = |n: usize| format!("{}{}", "<a>".repeat(n), "</a>".repeat(n));
    assert!(xml::parse(deep(200).as_bytes()).is_ok());
    assert!(xml::parse(deep(300).as_bytes()).is_err());
    assert!(xml::parse("<a>".repeat(1_000_000).as_bytes()).is_err());
}

#[test]
fn a_huge_timestamp_is_refused() {
    let body: &[u8] = &[0x12, 0, 0, 0];
    assert!(video::flv_frames(&[(9, 0, body), (9, 1000, body)], 24.0).is_some());
    assert!(video::flv_frames(&[(9, 0, body), (9, u32::MAX, body)], 24.0).is_none());
}

#[test]
fn a_failed_write_leaves_the_file() {
    let dir = std::env::temp_dir().join(format!("ide-xfl-write-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // A name as long as a name may be.
    let f = dir.join("n".repeat(255));
    ide_xfl::files::write_safely(&f, b"one").unwrap();
    ide_xfl::files::write_safely(&f, b"two").unwrap();
    assert_eq!(std::fs::read(&f).unwrap(), b"two");
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
    assert!(ide_xfl::files::write_safely(&dir.join("none/x"), b"x").is_err());
    let _ = std::fs::remove_dir_all(&dir);
}
