use std::os::unix::fs::PermissionsExt;

use super::TemporaryDirectory;

#[test]
fn only_its_user_can_guess_or_write_in_it() {
    let directories = [(); 2].map(|()| TemporaryDirectory::new("rsvelte-test").expect("create"));
    for directory in &directories {
        let mode = std::fs::metadata(&directory.path)
            .expect("read")
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o700);
        let name = directory.path.to_string_lossy();
        assert!(
            !name.contains(&format!("-{}", std::process::id())),
            "{name}"
        );
    }
    assert_ne!(directories[0].path, directories[1].path);
}
