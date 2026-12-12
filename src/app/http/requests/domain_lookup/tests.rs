use super::*;

#[test]
fn detects_a_repeated_domain_parameter_after_decoding() {
    assert!(repeats_domain("domain=example.com&dom%61in=example.net"));
    assert!(repeats_domain("domain=&domain="));
    assert!(!repeats_domain(
        "ignored=value&dom%61in=https%3A%2F%2Fexample.com%2F%3Fa%3Db"
    ));
    assert!(!repeats_domain("other=example.com&others=example.net"));
    assert!(!repeats_domain(""));
}
