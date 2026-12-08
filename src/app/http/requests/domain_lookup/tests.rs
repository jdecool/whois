use super::*;

#[test]
fn extracts_the_single_decoded_domain_parameter() {
    assert_eq!(
        api_input("ignored=value&dom%61in=https%3A%2F%2Fexample.com%2F%3Fa%3Db").unwrap(),
        "https://example.com/?a=b"
    );
    assert_eq!(api_input("other=example.com").unwrap(), "");
    assert_eq!(api_input("domain=").unwrap(), "");
    assert_eq!(
        api_input("domain=example.com&dom%61in=example.net"),
        Err("Specify the domain parameter only once.")
    );
}

#[tokio::test]
async fn validation_accepts_the_maximum_and_rejects_larger_input() {
    assert!(validate_input(&"a".repeat(2048)).await.is_ok());
    assert!(validate_input(&"a".repeat(2049)).await.is_err());
    assert!(validate_input("").await.is_err());
}
