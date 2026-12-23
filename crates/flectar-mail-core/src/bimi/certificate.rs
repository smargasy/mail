//! Mark certificates: an authority the BIMI Group lists states in one that a
//! logo belongs to a domain (draft-fetch-validation-vmc-wchuang). Both kinds
//! count, for a registered trademark (VMC) and for a logo in use (CMC). The
//! logo itself is inside, so nothing else has to be fetched or trusted.

use super::svg;
use base64::Engine as _;
use rustls::pki_types::{CertificateDer, TrustAnchor, UnixTime, pem::PemObject};
use std::{io::Read as _, sync::LazyLock};
use webpki::{
    CertRevocationList, EndEntityCert, ExpirationPolicy, KeyUsage, RevocationCheckDepth,
    RevocationOptionsBuilder, UnknownStatusPolicy,
};

/// A chain is at most the logo's certificate, an issuer or two and the root.
const MAX_CERTIFICATES: usize = 6;

/// id-kp-BrandIndicatorforMessageIdentification, 1.3.6.1.5.5.7.3.31. The
/// logo's certificate and its issuer both have to carry it, so a website's
/// certificate never counts.
const KEY_USAGE: KeyUsage = KeyUsage::required(&[43, 6, 1, 5, 5, 7, 3, 31]);
/// id-pe-logotype, 1.3.6.1.5.5.7.1.12 (RFC 9399).
const LOGOTYPE: &[u8] = &[43, 6, 1, 5, 5, 7, 1, 12];
/// id-ce-cRLDistributionPoints, 2.5.29.31.
const REVOCATION_LISTS: &[u8] = &[85, 29, 31];

static ROOTS: LazyLock<Vec<TrustAnchor<'static>>> = LazyLock::new(|| {
    const ROOTS: [&[u8]; 6] = [
        include_bytes!("roots/digicert.der"),
        include_bytes!("roots/entrust.der"),
        include_bytes!("roots/globalsign.der"),
        include_bytes!("roots/godaddy.der"),
        include_bytes!("roots/ssl-com-ecc.der"),
        include_bytes!("roots/ssl-com-rsa.der"),
    ];
    ROOTS
        .iter()
        .filter_map(|root| {
            let root = CertificateDer::from(*root);
            let anchor = webpki::anchor_from_trusted_cert(&root).ok()?;
            Some(anchor.to_owned())
        })
        .collect()
});

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Refusal {
    /// The certificate proves nothing for this domain.
    Invalid(&'static str),
    /// Whether it was revoked is unknown until newer lists are read.
    ListsNeeded,
}

/// A mark certificate and those of its issuers, as a domain publishes them.
pub(super) struct Chain(Vec<CertificateDer<'static>>);

impl Chain {
    pub(super) fn from_pem(pem: &[u8]) -> Option<Self> {
        let chain = CertificateDer::pem_slice_iter(pem)
            .take(MAX_CERTIFICATES + 1)
            .collect::<Result<Vec<_>, _>>()
            .ok()?;
        (!chain.is_empty() && chain.len() <= MAX_CERTIFICATES).then_some(Self(chain))
    }

    /// Checks everything but revocation, and says where the lists of revoked
    /// certificates are: for each certificate, the addresses that each hold
    /// its list. Only a certificate that passed may name an address.
    pub(super) fn revocation_lists(
        &self,
        domain: &str,
        now: UnixTime,
    ) -> Result<Vec<Vec<String>>, Refusal> {
        self.verify(domain, now, None)?
            .iter()
            .map(|certificate| {
                let lists = extension(certificate, REVOCATION_LISTS)
                    .and_then(list_addresses)
                    .unwrap_or_default();
                if lists.is_empty() {
                    return Err(Refusal::Invalid("it names no list of revoked certificates"));
                }
                Ok(lists)
            })
            .collect()
    }

    /// The logo the certificate holds for `domain`, once everything about it
    /// is checked. `lists` are the lists [`Self::revocation_lists`] names.
    pub(super) fn logo(
        &self,
        domain: &str,
        now: UnixTime,
        lists: &[Vec<u8>],
    ) -> Result<String, Refusal> {
        self.verify(domain, now, Some(lists))?;
        let logo = extension(&self.0[0], LOGOTYPE)
            .and_then(embedded_logo)
            .ok_or(Refusal::Invalid("it holds no logo"))?;
        if !svg::is_safe(&logo) {
            return Err(Refusal::Invalid("its logo isn't in the profile for logos"));
        }
        Ok(logo)
    }

    /// The certificates that lead to a root, without the root.
    fn verify(
        &self,
        domain: &str,
        now: UnixTime,
        lists: Option<&[Vec<u8>]>,
    ) -> Result<Vec<&[u8]>, Refusal> {
        let (first, issuers) = self
            .0
            .split_first()
            .ok_or(Refusal::Invalid("it is empty"))?;
        let certificate =
            EndEntityCert::try_from(first).map_err(|_| Refusal::Invalid("it can't be read"))?;
        if !certificate
            .valid_dns_names()
            .any(|name| names_domain(name, domain))
        {
            return Err(Refusal::Invalid("it is for another domain"));
        }
        let lists = lists
            .map(|lists| {
                lists
                    .iter()
                    .map(|list| {
                        webpki::BorrowedCertRevocationList::from_der(list)
                            .map(CertRevocationList::from)
                    })
                    .collect::<Result<Vec<_>, _>>()
            })
            .transpose()
            .map_err(|_| Refusal::ListsNeeded)?;
        let borrowed: Vec<_> = lists.iter().flatten().collect();
        let revocation = match lists {
            Some(_) => Some(
                RevocationOptionsBuilder::new(&borrowed)
                    .map_err(|_| Refusal::ListsNeeded)?
                    .with_depth(RevocationCheckDepth::Chain)
                    .with_status_policy(UnknownStatusPolicy::Deny)
                    .with_expiration_policy(ExpirationPolicy::Enforce)
                    .build(),
            ),
            None => None,
        };
        let path = certificate
            .verify_for_usage(
                rustls::crypto::ring::default_provider()
                    .signature_verification_algorithms
                    .all,
                &ROOTS,
                issuers,
                now,
                KEY_USAGE,
                revocation,
                None,
            )
            .map_err(|error| match error {
                webpki::Error::CrlExpired { .. } | webpki::Error::UnknownRevocationStatus => {
                    Refusal::ListsNeeded
                }
                webpki::Error::CertRevoked => Refusal::Invalid("it was revoked"),
                _ => Refusal::Invalid("no authority for logos vouches for it"),
            })?;
        let mut certificates = vec![first.as_ref()];
        let used: Vec<_> = path
            .intermediate_certificates()
            .map(|issuer| issuer.der())
            .collect();
        certificates.extend(
            issuers
                .iter()
                .filter(|issuer| used.contains(issuer))
                .map(|issuer| issuer.as_ref()),
        );
        Ok(certificates)
    }
}

/// Whether a certificate's `name` stands for the record `domain` publishes:
/// the domain, or the record's own name. Never a wildcard.
fn names_domain(name: &str, domain: &str) -> bool {
    let name = name.trim_end_matches('.');
    name.eq_ignore_ascii_case(domain)
        || name.split_once("._bimi.").is_some_and(|(selector, name)| {
            selector.eq_ignore_ascii_case("default") && name.eq_ignore_ascii_case(domain)
        })
}

const SEQUENCE: u8 = 0x30;
const OBJECT_IDENTIFIER: u8 = 0x06;
const OCTET_STRING: u8 = 0x04;
const IA5_STRING: u8 = 0x16;
/// A name in the form of an address (GeneralName, RFC 5280 section 4.2.1.6).
const ADDRESS: u8 = 0x86;

/// A DER value's tag and contents, and what comes after it.
fn value(der: &[u8]) -> Option<(u8, &[u8], &[u8])> {
    let (&tag, rest) = der.split_first()?;
    let (&length, rest) = rest.split_first()?;
    let (length, rest) = if length < 0x80 {
        (usize::from(length), rest)
    } else {
        // Three bytes of length are 16 MB, far above any certificate here.
        let bytes = usize::from(length & 0x7f);
        if !(1..=3).contains(&bytes) {
            return None;
        }
        let (length, rest) = rest.split_at_checked(bytes)?;
        let length = length
            .iter()
            .fold(0, |length, byte| length << 8 | usize::from(*byte));
        (length, rest)
    };
    let (contents, rest) = rest.split_at_checked(length)?;
    Some((tag, contents, rest))
}

/// The values inside a constructed one, up to the first that can't be read.
fn values(mut der: &[u8]) -> impl Iterator<Item = (u8, &[u8])> {
    std::iter::from_fn(move || {
        let (tag, contents, rest) = value(der)?;
        der = rest;
        Some((tag, contents))
    })
}

/// The contents of the first value inside `der` with this tag.
fn inside(der: &[u8], tag: u8) -> Option<&[u8]> {
    values(der).find_map(|(found, contents)| (found == tag).then_some(contents))
}

/// What the certificate's extension `id` holds (RFC 5280 section 4.1).
fn extension<'a>(certificate: &'a [u8], id: &[u8]) -> Option<&'a [u8]> {
    let signed = inside(inside(certificate, SEQUENCE)?, SEQUENCE)?;
    let extensions = inside(inside(signed, 0xa3)?, SEQUENCE)?;
    values(extensions).find_map(|(_, extension)| {
        (inside(extension, OBJECT_IDENTIFIER)? == id)
            .then(|| inside(extension, OCTET_STRING))
            .flatten()
    })
}

/// The addresses in a cRLDistributionPoints extension (RFC 5280 section
/// 4.2.1.13), which all hold the same list.
fn list_addresses(extension: &[u8]) -> Option<Vec<String>> {
    Some(
        values(inside(extension, SEQUENCE)?)
            .filter_map(|(_, point)| inside(inside(point, 0xa0)?, 0xa0))
            .flat_map(values)
            .filter(|(tag, _)| *tag == ADDRESS)
            .filter_map(|(_, address)| String::from_utf8(address.to_vec()).ok())
            .collect(),
    )
}

/// The logo in a logotype extension (RFC 9399 section 4.1): the subject's,
/// written into the certificate as a data: address. A logo that is only
/// linked from there isn't covered by the certificate's word alone.
fn embedded_logo(extension: &[u8]) -> Option<String> {
    // LogotypeExtn, subjectLogo, direct, image.
    let images = inside(inside(inside(extension, SEQUENCE)?, 0xa2)?, 0xa0)?;
    let details = inside(inside(inside(images, SEQUENCE)?, SEQUENCE)?, SEQUENCE)?;
    let address = values(details)
        .filter(|(tag, _)| *tag == SEQUENCE)
        .find_map(|(_, addresses)| inside(addresses, IA5_STRING))?;
    let data = std::str::from_utf8(address)
        .ok()?
        .strip_prefix("data:image/svg+xml;base64,")?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data)
        .ok()?;
    let bytes = if bytes.starts_with(&[0x1f, 0x8b]) {
        let mut whole = Vec::new();
        flate2::read::GzDecoder::new(bytes.as_slice())
            .take(svg::MAX_BYTES as u64 + 1)
            .read_to_end(&mut whole)
            .ok()?;
        whole
    } else {
        bytes
    };
    if bytes.len() > svg::MAX_BYTES {
        return None;
    }
    String::from_utf8(bytes).ok()
}

#[cfg(test)]
mod tests;
