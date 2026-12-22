/// Saving over a file keeps the old one until the new one is whole, its permissions and a
/// link to it, and refuses a read-only one.
#[cfg(unix)]
#[test]
fn files_are_replaced_whole() {
    use ide_jsfl::files::write_safely;
    use std::os::unix::fs::PermissionsExt as _;
    let dir = std::env::temp_dir().join(format!("jsfl-safely-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (a, link) = (dir.join("a.fla"), dir.join("link.fla"));
    write_safely(&a, b"one").unwrap();
    std::fs::set_permissions(&a, std::fs::Permissions::from_mode(0o640)).unwrap();
    std::os::unix::fs::symlink(&a, &link).unwrap();
    write_safely(&link, b"two").unwrap();
    assert_eq!(std::fs::read(&a).unwrap(), b"two");
    assert!(std::fs::symlink_metadata(&link).unwrap().is_symlink());
    let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&a), 0o640);
    std::fs::set_permissions(&a, std::fs::Permissions::from_mode(0o440)).unwrap();
    let e = write_safely(&a, b"three").unwrap_err();
    assert_eq!(e.kind(), std::io::ErrorKind::PermissionDenied);
    assert_eq!(std::fs::read(&a).unwrap(), b"two");
    // Nothing left over.
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
    let _ = std::fs::remove_dir_all(&dir);
}
