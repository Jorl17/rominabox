/// Arguments for the builder's NSIS setup.
pub fn arguments(_update: bool) -> &'static [&'static str] {
    &["/P", "/UPDATE"]
}

#[test]
fn first_install_allows_setup_to_install_webview2() {
    assert_eq!(arguments(false), ["/P"]);
    assert_eq!(arguments(true), ["/P", "/UPDATE"]);
}
