use serde_json::json;

use super::*;

impl RdapClient {
    pub(crate) fn for_testing(
        bootstrap_url: String,
        unlisted: HashMap<String, Vec<Url>>,
        certificate: reqwest::Certificate,
    ) -> Self {
        Self {
            http: Self::http_builder()
                .no_proxy()
                .tls_built_in_root_certs(false)
                .add_root_certificate(certificate)
                .build()
                .expect("build fixture RDAP client"),
            bootstrap_url,
            directory: Mutex::new(None),
            unlisted,
        }
    }

    pub(crate) async fn expire_directory_for_testing(&self) {
        self.directory.lock().await.as_mut().unwrap().loaded_at -= DIRECTORY_TTL;
    }
}

#[test]
fn normalizes_to_the_registry_domain() {
    for (input, expected) in [
        ("example.com", "example.com"),
        (
            "http://WWW.Example.COM.:8080/path?q=1#fragment",
            "example.com",
        ),
        ("www.example.co.uk", "example.co.uk"),
        ("my.user.blogspot.com", "blogspot.com"),
        ("https://www.bücher.de/", "xn--bcher-kva.de"),
        ("www.example-domain.com", "example-domain.com"),
    ] {
        assert_eq!(registered_domain(input), Ok(expected.to_owned()), "{input}");
    }
}

#[test]
fn rejects_inputs_without_a_valid_registrable_domain() {
    let long_label = format!("{}.example.com", "a".repeat(64));
    let long_host = format!("{0}.{0}.{0}.{1}.com", "a".repeat(63), "b".repeat(58));
    for input in [
        "",
        "localhost",
        "co.uk",
        "127.0.0.1",
        "[::1]",
        "https://",
        "ftp://example.com",
        "https://user@example.com",
        "https://:pass@example.com",
        "www.example.com/a b",
        "www.example.com/a\tb",
        "www.example.com\\path",
        "www..example.com",
        "-bad.example.com",
        "bad-.example.com",
        "bad_.example.com",
        long_label.as_str(),
        long_host.as_str(),
    ] {
        assert_eq!(
            registered_domain(input),
            Err(LookupError::InvalidDomain),
            "{input}"
        );
    }
}

#[test]
fn permits_the_dns_length_boundaries() {
    let host = format!("{0}.{0}.{0}.{1}.com", "a".repeat(63), "b".repeat(57));
    assert_eq!(host.len(), 253);
    assert_eq!(
        registered_domain(&host),
        Ok(format!("{}.com", "b".repeat(57)))
    );
}

#[test]
fn uses_first_nonblank_formatted_registrar_name() {
    let document = json!({
        "objectClassName": "domain",
        "entities": [
            {"roles": ["registrant"], "handle": "WRONG"},
            {"roles": ["billing", "registrar"], "handle": "FALLBACK", "vcardArray": [
                "vcard", [
                    ["org", {}, "text", "Wrong property"],
                    ["fn", {}, "text"],
                    ["fn", {}, "text", 123],
                    ["fn", {}, "text", "  "],
                    ["fn", {}, "text", "Actual name"],
                    ["fn", {}, "text", "Second name"]
                ]
            ]},
            {"roles": ["registrar"], "handle": "SECOND"}
        ],
        "nameservers": [
            {"ldhName": "NS2.EXAMPLE.COM"},
            {"unicodeName": "BÜCHER.EXAMPLE.COM", "ldhName": "XN--BCHER-KVA.EXAMPLE.COM"},
            {"ldhName": "ns2.example.com"},
            {}
        ]
    });
    let record = DomainRecord::deserialize(&document).unwrap();
    let registration =
        Registration::from_record(record, "rdap.example.com".into(), document.clone());

    assert_eq!(registration.registrar.as_deref(), Some("Actual name"));
    assert_eq!(
        registration.nameservers,
        ["bücher.example.com", "ns2.example.com"]
    );
    assert_eq!(registration.rdap, document);
}

#[test]
fn uses_the_organization_when_the_registrar_has_no_formatted_name() {
    let document = json!({
        "objectClassName": "domain",
        "entities": [
            {"roles": ["registrar"], "handle": "REG-123", "vcardArray": [
                "vcard", [
                    ["version", {}, "text", "4.0"],
                    ["fn", {}, "text", " "],
                    ["org", {}, "text", "Example Registrar SA"]
                ]
            ]}
        ]
    });
    let record = DomainRecord::deserialize(&document).unwrap();
    let registration = Registration::from_record(record, "rdap.example.com".into(), document);
    assert_eq!(
        registration.registrar.as_deref(),
        Some("Example Registrar SA")
    );
}

#[test]
fn ships_a_valid_url_for_each_unlisted_rdap_service() {
    let client = RdapClient::new().unwrap();
    for extension in ["ch", "li"] {
        assert_eq!(
            client.unlisted[extension][0].scheme(),
            "https",
            "{extension}"
        );
    }
}

#[test]
fn uses_the_handle_when_the_registrar_has_no_formatted_name() {
    for vcard in [
        json!(null),
        json!(["vcard", "invalid"]),
        json!(["vcard", []]),
    ] {
        let document = json!({
            "objectClassName": "domain",
            "entities": [
                {"roles": ["registrar"], "handle": "REG-123", "vcardArray": vcard}
            ]
        });
        let record = DomainRecord::deserialize(&document).unwrap();
        let registration = Registration::from_record(record, "rdap.example.com".into(), document);
        assert_eq!(registration.registrar.as_deref(), Some("REG-123"));
    }
}
