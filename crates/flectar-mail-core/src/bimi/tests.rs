use super::*;

fn texts(texts: &[&str]) -> Vec<String> {
    texts.iter().map(|text| (*text).to_owned()).collect()
}

/// A logo says the mail is the company's, so mail has to have passed DMARC
/// for the company's domain. Microsoft's own check alone doesn't say that.
#[test]
fn only_mail_that_passed_dmarc_gets_a_logo() {
    use SenderVerification::*;
    let domain = |verification| logo_domain("News <news@mail.shop.co.uk", verification);
    for verification in [Domain, Bimi, Brand] {
        assert_eq!(domain(verification).as_deref(), Some("shop.co.uk"));
    }
    for verification in [None, Microsoft] {
        assert_eq!(domain(verification), Option::None);
    }
}

#[test]
fn a_person_s_address_at_a_mail_service_gets_no_logo() {
    let domain = |address| logo_domain(address, SenderVerification::Domain);
    assert_eq!(domain("someone@gmail.com"), None);
    assert_eq!(domain("someone@co.uk"), None);
    assert_eq!(domain("someone@localhost"), None);
    assert_eq!(domain("someone@[192.0.2.1]"), None);
    assert_eq!(domain("no address"), None);
    // One account at a host for many is a domain of its own.
    assert_eq!(domain("a@one.github.io").as_deref(), Some("one.github.io"));
}

#[test]
fn a_logo_needs_a_policy_that_turns_forged_mail_away() {
    let strict = |record: &str| turns_away_forgeries(&texts(&[record]));
    assert!(strict("v=DMARC1; p=reject; rua=mailto:a@brand.example"));
    assert!(strict("v=DMARC1;p=Quarantine;sp=reject;pct=100"));
    for record in [
        "v=DMARC1; p=none",
        "v=DMARC1; p=reject; sp=none",
        "v=DMARC1; p=quarantine; pct=50",
        "v=DMARC1; p=reject; t=y",
        "v=DMARC1; rua=mailto:a@brand.example",
        "p=reject; v=DMARC1",
        "",
    ] {
        assert!(!strict(record), "{record}");
    }
    assert!(!turns_away_forgeries(&texts(&[
        "v=DMARC1; p=reject",
        "v=DMARC1; p=none"
    ])));
}

/// A record with only a logo is the domain's own claim.
#[test]
fn a_logo_without_a_certificate_is_not_looked_for() {
    let evidence = |records: &[&str]| evidence(&texts(records)).map(String::from);
    let certified = "v=BIMI1; l=https://logo.brand.com/a.svg; a=https://logo.brand.com/a.pem;";
    assert_eq!(
        evidence(&["another=text", certified]).as_deref(),
        Some("https://logo.brand.com/a.pem")
    );
    for records in [
        &["v=BIMI1; l=https://logo.brand.com/a.svg"][..],
        &["v=BIMI1; l=https://logo.brand.com/a.svg; a="],
        &["v=BIMI1; l=; a=;"],
        &["v=BIMI1; a=http://logo.brand.com/a.pem"],
        &["v=BIMI1; a=https://192.168.1.1/a.pem"],
        &["a=https://logo.brand.com/a.pem; v=BIMI1"],
        &["v=BIMI2; a=https://logo.brand.com/a.pem"],
        &[certified, certified],
        &[],
    ] {
        assert_eq!(evidence(records), None, "{records:?}");
    }
}

/// A domain without a logo is asked about once a week, not each time its
/// mail is listed.
#[tokio::test]
async fn that_a_domain_has_no_logo_is_kept() {
    let folder = tempfile::tempdir().unwrap();
    let files = Files::new(folder.path(), "brand.example");
    assert!(!files.nothing.exists());
    write(&files.nothing, &[]).await;
    assert_eq!(logo(folder.path(), "brand.example").await.unwrap(), None);

    let old = std::time::SystemTime::now() - NOTHING_FOR - Duration::from_secs(60);
    std::fs::File::options()
        .write(true)
        .open(&files.nothing)
        .unwrap()
        .set_modified(old)
        .unwrap();
    assert!(read_fresh(&files.nothing, NOTHING_FOR, 0).await.is_none());
}
