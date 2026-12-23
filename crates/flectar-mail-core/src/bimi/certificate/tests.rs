use super::*;
use std::time::Duration;

const PUBLISHED: &[u8] = include_bytes!("../../../tests/fixtures/bimi/digicert.pem");
const DOMAIN: &str = "digicert.com";
/// 2026-12-24, when the fixtures hold.
const THEN: u64 = 1_798_070_400;

fn at(seconds: u64) -> UnixTime {
    UnixTime::since_unix_epoch(Duration::from_secs(seconds))
}

fn lists() -> Vec<Vec<u8>> {
    vec![
        include_bytes!("../../../tests/fixtures/bimi/digicert-issuer.crl").to_vec(),
        include_bytes!("../../../tests/fixtures/bimi/digicert-root.crl").to_vec(),
    ]
}

fn published() -> Chain {
    Chain::from_pem(PUBLISHED).unwrap()
}

#[test]
fn every_root_is_read() {
    assert_eq!(ROOTS.len(), 6);
}

#[test]
fn a_certified_logo_is_taken_from_its_certificate() {
    let logo = published().logo(DOMAIN, at(THEN), &lists()).unwrap();
    assert!(logo.contains("<svg") && logo.contains("tiny-ps"));
    let named = published().revocation_lists(DOMAIN, at(THEN)).unwrap();
    assert_eq!(named.len(), 2, "the certificate's and its issuer's");
    assert!(named.iter().flatten().all(|url| url.ends_with(".crl")));
}

#[test]
fn a_certificate_counts_only_for_the_domain_it_names() {
    for domain in [
        "brand.example",
        "com",
        "notdigicert.com",
        "digicert.com.brand.example",
        "news.digicert.com",
    ] {
        assert_eq!(
            published().logo(domain, at(THEN), &lists()),
            Err(Refusal::Invalid("it is for another domain")),
            "{domain}"
        );
    }
}

#[test]
fn a_certificate_counts_only_while_it_is_valid() {
    let year = 365 * 24 * 60 * 60;
    for time in [THEN - year, THEN + year] {
        assert_eq!(
            published().revocation_lists(DOMAIN, at(time)),
            Err(Refusal::Invalid("no authority for logos vouches for it"))
        );
    }
}

/// Without a list that is still good, a certificate isn't known to be good.
#[test]
fn a_certificate_counts_only_when_it_is_known_not_to_be_revoked() {
    let needed = Err(Refusal::ListsNeeded);
    let lists = lists();
    assert_eq!(published().logo(DOMAIN, at(THEN), &[]), needed);
    assert_eq!(published().logo(DOMAIN, at(THEN), &lists[..1]), needed);
    assert_eq!(published().logo(DOMAIN, at(THEN), &lists[1..]), needed);
    assert_eq!(
        published().logo(DOMAIN, at(THEN), &[lists[0].clone(), b"<html>".to_vec()]),
        needed
    );
    let month = 30 * 24 * 60 * 60;
    assert_eq!(published().logo(DOMAIN, at(THEN + month), &lists), needed);
}

#[test]
fn a_changed_certificate_is_refused() {
    let mut chain = published();
    let mut changed = chain.0[0].to_vec();
    // A byte of the logo.
    let logo = changed
        .windows(5)
        .position(|bytes| bytes == b"data:")
        .unwrap();
    changed[logo + 200] ^= 1;
    chain.0[0] = changed.into();
    assert_eq!(
        chain.logo(DOMAIN, at(THEN), &lists()),
        Err(Refusal::Invalid("no authority for logos vouches for it"))
    );
}

/// The certificates a website shows say nothing about logos, whoever issued
/// them.
#[test]
fn a_certificate_no_logo_authority_issued_is_refused() {
    let website = Chain::from_pem(include_bytes!("../../../tests/fixtures/tls/server.pem"));
    let refused = website.unwrap().revocation_lists("localhost", at(THEN));
    assert_eq!(
        refused,
        Err(Refusal::Invalid("no authority for logos vouches for it"))
    );
    // A certificate that issues others is none for a logo either.
    let mut chain = published();
    chain.0.remove(0);
    assert!(matches!(
        chain.logo(DOMAIN, at(THEN), &lists()),
        Err(Refusal::Invalid(_))
    ));
}

#[test]
fn what_is_no_certificate_is_refused() {
    assert!(Chain::from_pem(b"").is_none());
    assert!(Chain::from_pem(b"<svg/>").is_none());
    assert!(Chain::from_pem(&PUBLISHED.repeat(3)).is_none());
}

#[test]
fn a_name_stands_for_its_domain_or_its_record() {
    assert!(names_domain("Brand.example", "brand.example"));
    assert!(names_domain("default._bimi.brand.example", "brand.example"));
    assert!(!names_domain("other._bimi.brand.example", "brand.example"));
    assert!(!names_domain("*.example", "brand.example"));
    assert!(!names_domain("mail.brand.example", "brand.example"));
}

/// A value in DER.
fn der(tag: u8, contents: &[u8]) -> Vec<u8> {
    let length = u16::try_from(contents.len()).unwrap().to_be_bytes();
    [&[tag, 0x82], &length[..], contents].concat()
}

fn logotype(address: &str) -> Vec<u8> {
    let details = [
        der(IA5_STRING, b"image/svg+xml"),
        der(SEQUENCE, &der(SEQUENCE, &[])),
        der(SEQUENCE, &der(IA5_STRING, address.as_bytes())),
    ]
    .concat();
    let images = der(SEQUENCE, &der(SEQUENCE, &der(SEQUENCE, &details)));
    der(SEQUENCE, &der(0xa2, &der(0xa0, &images)))
}

#[test]
fn only_a_logo_inside_the_certificate_is_taken() {
    let encode = |bytes: &[u8]| {
        let data = base64::engine::general_purpose::STANDARD.encode(bytes);
        logotype(&format!("data:image/svg+xml;base64,{data}"))
    };
    assert_eq!(embedded_logo(&encode(b"<svg/>")).unwrap(), "<svg/>");
    assert_eq!(embedded_logo(&logotype("https://logo.example/a.svg")), None);
    assert_eq!(embedded_logo(&logotype("data:image/png;base64,AAAA")), None);
    // A small file that unpacks to a large one.
    let mut packed = Vec::new();
    std::io::copy(
        &mut flate2::read::GzEncoder::new(
            std::io::repeat(b' ').take(64 * 1024 * 1024),
            flate2::Compression::best(),
        ),
        &mut packed,
    )
    .unwrap();
    assert_eq!(
        embedded_logo(&encode(&packed[..packed.len().min(40_000)])),
        None
    );
    assert_eq!(embedded_logo(&encode(&packed)), None);
}

#[test]
fn damaged_values_are_refused() {
    let whole = logotype("data:image/svg+xml;base64,PHN2Zy8+");
    assert_eq!(embedded_logo(&whole).unwrap(), "<svg/>");
    for end in 0..whole.len() {
        assert_eq!(embedded_logo(&whole[..end]), None);
        assert_eq!(extension(&whole[..end], LOGOTYPE), None);
    }
    assert_eq!(value(&[SEQUENCE, 0x84, 0xff, 0xff, 0xff, 0xff]), None);
    assert_eq!(value(&[SEQUENCE, 0x80]), None);
}
