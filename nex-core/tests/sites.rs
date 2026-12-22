use std::path::Path;

use nex_core::sites::{mime_for, valid_name, SiteError, SiteStore};

#[test]
fn name_rules_block_path_tricks() {
    assert!(valid_name("blog-1_x"));
    assert!(!valid_name(""));
    assert!(!valid_name("../etc"));
    assert!(!valid_name("a/b"));
    assert!(!valid_name("a.b"));
    assert!(!valid_name(&"a".repeat(65)));
}

#[test]
fn create_toggle_delete_lifecycle() {
    let s = SiteStore::in_memory().unwrap();
    assert_eq!(s.create("blog"), Ok(()));
    assert_eq!(s.create("blog"), Err(SiteError::Exists));
    assert_eq!(s.create("bad/name"), Err(SiteError::InvalidName));
    assert_eq!(s.is_active("blog"), Ok(true));

    s.set_active("blog", false).unwrap();
    assert_eq!(s.is_active("blog"), Ok(false));
    assert_eq!(s.set_active("nope", true), Err(SiteError::NotFound));

    assert_eq!(s.list().unwrap().len(), 1);
    s.delete("blog").unwrap();
    assert_eq!(s.is_active("blog"), Ok(false));
    assert_eq!(s.delete("blog"), Err(SiteError::NotFound));
}

#[test]
fn mime_types_for_common_files() {
    assert_eq!(mime_for(Path::new("index.html")), "text/html; charset=utf-8");
    assert_eq!(mime_for(Path::new("app.JS")), "text/javascript; charset=utf-8");
    assert_eq!(mime_for(Path::new("x.unknown")), "application/octet-stream");
}
