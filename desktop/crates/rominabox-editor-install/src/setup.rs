/// Arguments for the builder's NSIS setup.
pub fn arguments(update: bool) -> &'static [&'static str] {
    if update {
        &["/P", "/UPDATE"]
    } else {
        &["/P"]
    }
}

#[test]
fn first_install_allows_setup_to_install_webview2() {
    assert_eq!(arguments(false), ["/P"]);
    assert_eq!(arguments(true), ["/P", "/UPDATE"]);
}
