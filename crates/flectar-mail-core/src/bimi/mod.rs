//! A sender's own logo beside its mail: Brand Indicators for Message
//! Identification (draft-brand-indicators-for-message-identification).
//!
//! A logo beside a name says the mail is really theirs, so three things have
//! to hold. The receiving server vouches that the message passed DMARC for
//! its From domain. The domain tells everyone to turn away mail that fails
//! it. And an authority certified that the logo is the domain's. The draft
//! lets a receiver show a logo that a domain merely claims, but then anyone
//! who registers a domain could show anyone's logo, so those aren't shown.
//!
//! Looking for a logo tells the network which domain is asked about, and the
//! domain that someone here gets its mail. So it happens only when the user
//! turned logos on, and only for a whole registered domain: a sender could
//! give each recipient a subdomain of its own and see who reads their mail.
//! What was found, and that nothing was, is kept on this device.

mod certificate;
mod fetch;
mod svg;

use crate::error::{CoreError, Result};
use crate::models::SenderVerification;
use crate::net::dns;
use certificate::{Chain, Refusal};
use rustls::pki_types::UnixTime;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::time::Duration;

const MAX_CERTIFICATE_BYTES: usize = 256 * 1024;
const MAX_LIST_BYTES: usize = 2 * 1024 * 1024;
const FOUND_FOR: Duration = Duration::from_secs(30 * 24 * 60 * 60);
const NOTHING_FOR: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// The domain whose logo may show beside mail from `address`, given what
/// the receiving server says of the message. `None` for mail that didn't
/// pass DMARC, and for domains where anyone can have an address: the
/// person who wrote isn't the company that runs the service.
pub fn logo_domain(address: &str, verification: SenderVerification) -> Option<String> {
    if !matches!(
        verification,
        SenderVerification::Domain | SenderVerification::Bimi | SenderVerification::Brand
    ) {
        return None;
    }
    let (_, host) = address.rsplit_once('@')?;
    let host = idna::domain_to_ascii_strict(host.trim().trim_end_matches('.')).ok()?;
    let domain = psl::domain_str(&host)?;
    (dns::is_host_name(domain) && !crate::remote_images::shared_domain(domain))
        .then(|| domain.to_owned())
}

/// The certified logo of `domain`, as an SVG that is safe to draw, or `None`
/// when it has none. An error means it is worth asking again later.
pub(crate) async fn logo(cache: &Path, domain: &str) -> Result<Option<String>> {
    let files = Files::new(cache, domain);
    if let Some(pem) = read_fresh(&files.certificate, FOUND_FOR, MAX_CERTIFICATE_BYTES).await {
        // Checked again each time: it can expire or be revoked meanwhile.
        match checked_logo(cache, &pem, domain).await {
            Ok(Ok(logo)) => return Ok(Some(logo)),
            Ok(Err(_)) => {
                let _ = tokio::fs::remove_file(&files.certificate).await;
            }
            Err(error) => return Err(error),
        }
    }
    if read_fresh(&files.nothing, NOTHING_FOR, 0).await.is_some() {
        return Ok(None);
    }
    // The device's resolver asks the network directly, which a proxy is
    // there to avoid.
    if !fetch::connects_directly(domain) {
        return Ok(None);
    }
    let Some(location) = certificate_address(domain).await? else {
        write(&files.nothing, &[]).await;
        return Ok(None);
    };
    let Some(pem) = fetch::bytes(&location, MAX_CERTIFICATE_BYTES).await? else {
        write(&files.nothing, &[]).await;
        return Ok(None);
    };
    match checked_logo(cache, &pem, domain).await? {
        Ok(logo) => {
            write(&files.certificate, &pem).await;
            let _ = tokio::fs::remove_file(&files.nothing).await;
            Ok(Some(logo))
        }
        Err(reason) => {
            tracing::debug!(reason, "a domain's logo certificate was refused");
            write(&files.nothing, &[]).await;
            Ok(None)
        }
    }
}

/// Where `domain` publishes its mark certificate, when its records let a
/// logo show.
async fn certificate_address(domain: &str) -> Result<Option<url::Url>> {
    let Some(dmarc) = dns::texts(&format!("_dmarc.{domain}")).await else {
        // Its mail passed DMARC, so there is a policy: the question failed.
        return Err(CoreError::Network(
            "the domain's policy can't be read".into(),
        ));
    };
    if !turns_away_forgeries(&dmarc) {
        return Ok(None);
    }
    let records = dns::texts(&format!("default._bimi.{domain}"))
        .await
        .unwrap_or_default();
    Ok(evidence(&records))
}

/// A record's tags, in the form DMARC and BIMI share (RFC 7489 section 6.3).
/// `None` unless it starts with `version`.
fn tags<'a>(record: &'a str, version: &str) -> Option<Vec<(&'a str, &'a str)>> {
    let tags: Vec<_> = record
        .split(';')
        .filter_map(|tag| tag.split_once('='))
        .map(|(name, value)| (name.trim(), value.trim()))
        .collect();
    (*tags.first()? == ("v", version)).then_some(tags)
}

fn tag<'a>(tags: &[(&'a str, &'a str)], name: &str) -> Option<&'a str> {
    tags.iter()
        .find_map(|(found, value)| found.eq_ignore_ascii_case(name).then_some(*value))
}

/// The one record of `version` among a name's texts. Several count as none.
fn only_record<'a>(texts: &'a [String], version: &str) -> Option<Vec<(&'a str, &'a str)>> {
    let mut records = texts.iter().filter_map(|text| tags(text, version));
    let record = records.next()?;
    records.next().is_none().then_some(record)
}

/// Whether the domain's DMARC policy has all mail that fails turned away or
/// filed as spam, for its subdomains too. BIMI requires that (section 7.1).
fn turns_away_forgeries(texts: &[String]) -> bool {
    let Some(policy) = only_record(texts, "DMARC1") else {
        return false;
    };
    let strict = |value: &str| {
        value.eq_ignore_ascii_case("quarantine") || value.eq_ignore_ascii_case("reject")
    };
    tag(&policy, "p").is_some_and(strict)
        && tag(&policy, "sp").is_none_or(strict)
        && tag(&policy, "pct").is_none_or(|share| share == "100")
        // A policy that is only being tried out (DMARCbis).
        && !tag(&policy, "t").is_some_and(|test| test.eq_ignore_ascii_case("y"))
}

/// The address of the certificate in a domain's BIMI record. A record with
/// only a logo, or with neither, gives none.
fn evidence(texts: &[String]) -> Option<url::Url> {
    let record = only_record(texts, "BIMI1")?;
    let address = url::Url::parse(tag(&record, "a")?).ok()?;
    fetch::is_allowed(&address).then_some(address)
}

/// The logo a certificate proves, or why it proves none. An error means that
/// couldn't be found out.
async fn checked_logo(
    cache: &Path,
    pem: &[u8],
    domain: &str,
) -> Result<std::result::Result<String, &'static str>> {
    let Some(chain) = Chain::from_pem(pem) else {
        return Ok(Err("it can't be read"));
    };
    let now = UnixTime::now();
    let needed = match chain.revocation_lists(domain, now) {
        Ok(needed) => needed,
        Err(refusal) => return refused(refusal),
    };
    let mut lists = Vec::with_capacity(needed.len());
    let mut kept = true;
    for addresses in &needed {
        match read(&list_file(cache, addresses), MAX_LIST_BYTES).await {
            Some(list) => lists.push(list),
            None => kept = false,
        }
    }
    if kept {
        // Lists say themselves until when they hold.
        match chain.logo(domain, now, &lists) {
            Ok(logo) => return Ok(Ok(logo)),
            Err(Refusal::ListsNeeded) => {}
            Err(refusal) => return refused(refusal),
        }
    }
    if !fetch::connects_directly(domain) {
        return Err(CoreError::Network(
            "a logo's certificate can't be checked through a proxy".into(),
        ));
    }
    lists.clear();
    for addresses in &needed {
        let list = fetch::first_of(addresses, MAX_LIST_BYTES).await?;
        write(&list_file(cache, addresses), &list).await;
        lists.push(list);
    }
    match chain.logo(domain, now, &lists) {
        Ok(logo) => Ok(Ok(logo)),
        Err(refusal) => refused(refusal),
    }
}

fn refused<T>(refusal: Refusal) -> Result<std::result::Result<T, &'static str>> {
    match refusal {
        Refusal::Invalid(reason) => Ok(Err(reason)),
        Refusal::ListsNeeded => Err(CoreError::Network(
            "whether a logo's certificate was revoked isn't known".into(),
        )),
    }
}

/// Where a domain's certificate is kept, or that it has none.
struct Files {
    certificate: PathBuf,
    nothing: PathBuf,
}

impl Files {
    fn new(cache: &Path, domain: &str) -> Self {
        let name = file_name(domain);
        Self {
            certificate: cache.join(format!("{name}.pem")),
            nothing: cache.join(format!("{name}.none")),
        }
    }
}

fn list_file(cache: &Path, addresses: &[String]) -> PathBuf {
    cache.join(format!("{}.crl", file_name(&addresses.join(" "))))
}

fn file_name(of: &str) -> String {
    let digest = Sha256::digest(of.as_bytes());
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

async fn read_fresh(path: &Path, age: Duration, max_bytes: usize) -> Option<Vec<u8>> {
    let modified = tokio::fs::metadata(path).await.ok()?.modified().ok()?;
    // A file from the future is as good as none.
    if modified.elapsed().ok()? > age {
        return None;
    }
    read(path, max_bytes).await
}

async fn read(path: &Path, max_bytes: usize) -> Option<Vec<u8>> {
    let length = tokio::fs::metadata(path).await.ok()?.len();
    if length > max_bytes as u64 {
        return None;
    }
    tokio::fs::read(path).await.ok()
}

/// Keeps `bytes` for next time. Without it, they are only asked for again.
async fn write(path: &Path, bytes: &[u8]) {
    if let Some(folder) = path.parent() {
        let _ = tokio::fs::create_dir_all(folder).await;
    }
    if let Err(error) = tokio::fs::write(path, bytes).await {
        tracing::debug!(%error, "could not keep a logo's file");
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod live;
