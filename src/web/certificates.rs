//! Reads the certificates that websites show, and remembers those that you accepted although
//! macOS doesn't trust them. Only the warning page of `failure_page.rs` can accept one.

use crate::tabs::{Certificate, CertificateProblem};
use objc2::{
    ClassType as _, msg_send,
    rc::Retained,
    runtime::{AnyObject, Sel},
    sel,
};
use objc2_core_foundation::{
    CFArray, CFDictionary, CFError, CFNumber, CFRetained, CFString, CFType,
};
use objc2_foundation::{
    NSError, NSString, NSURL, NSURLAuthenticationChallenge, NSURLAuthenticationMethodServerTrust,
    NSURLCredential, NSURLSessionAuthChallengeDisposition, ns_string,
};
use objc2_security::{
    SecCertificate, SecTrust, errSecCertificateExpired, errSecCertificateNotValidYet,
    errSecCertificateRevoked, errSecCreateChainFailed, errSecHostNameMismatch, errSecNotTrusted,
    kSecOIDCommonName, kSecOIDOrganizationName, kSecOIDSubjectAltName, kSecOIDX509V1IssuerName,
    kSecOIDX509V1ValidityNotAfter, kSecOIDX509V1ValidityNotBefore, kSecPropertyKeyLabel,
    kSecPropertyKeyValue,
};
use std::{
    cell::RefCell,
    mem,
    ptr::{self, NonNull},
    rc::Rc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// From 1970 to 2001, where the times of macOS begin.
const SECONDS_BEFORE_2001: f64 = 978_307_200.;

/// Where a certificate was shown. Another port may be another server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Server {
    host: String,
    port: isize,
}

impl Server {
    /// `None` if this address isn't encrypted.
    pub fn at(url: &NSURL) -> Option<Self> {
        let is_encrypted = url
            .scheme()
            .is_some_and(|scheme| scheme.to_string().eq_ignore_ascii_case("https"));
        let host = url.host().filter(|_| is_encrypted)?;
        Some(Self {
            host: host.to_string().to_lowercase(),
            port: url.port().map_or(443, |port| port.as_isize()),
        })
    }
}

/// One that a server showed, with the exact bytes, so that another one is never taken for it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct ShownCertificate {
    pub server: Server,
    pub certificate: Certificate,
    bytes: Vec<u8>,
}

impl ShownCertificate {
    /// The one that made a page fail. `None` if it failed for another reason.
    pub fn that_was_refused(error: &NSError, url: &NSURL) -> Option<Self> {
        let trust = error
            .userInfo()
            .objectForKey(ns_string!("NSURLErrorFailingURLPeerTrustErrorKey"))?;
        // SAFETY: Every object of Core Foundation can be asked for its type, and so can every
        // other object.
        let trust: &CFType = unsafe { &*Retained::as_ptr(&trust).cast() };
        let trust = trust.downcast_ref::<SecTrust>()?;
        let problem = find_problem(trust)?;
        let mut shown = Self::read(trust, Server::at(url)?)?;
        shown.certificate.problem = Some(problem);
        Some(shown)
    }

    /// Without its problem, which needs more work to find.
    fn read(trust: &SecTrust, server: Server) -> Option<Self> {
        let certificate = find_certificate_of_website(trust)?;
        Some(Self {
            server,
            certificate: describe_certificate(&certificate),
            // SAFETY: It only reads the certificate.
            bytes: unsafe { certificate.data() }.to_vec(),
        })
    }

    /// As in Chrome, you can't go on if the certificate was taken back.
    pub fn can_be_accepted(&self) -> bool {
        self.certificate.problem != Some(CertificateProblem::Revoked)
    }
}

/// Those that you accepted, until the browser quits. Shared by all pages.
#[derive(Clone, Default)]
pub(super) struct AcceptedCertificates(Rc<RefCell<Vec<ShownCertificate>>>);

impl AcceptedCertificates {
    /// Only this certificate, and only from this server.
    pub fn accept(&self, shown: ShownCertificate) {
        let mut accepted = self.0.borrow_mut();
        accepted.retain(|known| known.server != shown.server);
        accepted.push(shown);
    }

    fn find(&self, server: &Server, bytes: &[u8]) -> Option<ShownCertificate> {
        let accepted = self.0.borrow();
        let mut accepted = accepted.iter();
        accepted
            .find(|known| known.server == *server && known.bytes == bytes)
            .cloned()
    }

    /// Whether to go on with a server. Leaves everything to macOS, except for a certificate
    /// that you accepted.
    pub fn answer(
        &self,
        challenge: &NSURLAuthenticationChallenge,
        answer: &dyn Fn(NSURLSessionAuthChallengeDisposition, *mut NSURLCredential),
    ) {
        match self.find_credential(challenge) {
            Some(credential) => answer(
                NSURLSessionAuthChallengeDisposition::UseCredential,
                Retained::as_ptr(&credential).cast_mut(),
            ),
            None => answer(
                NSURLSessionAuthChallengeDisposition::PerformDefaultHandling,
                ptr::null_mut(),
            ),
        }
    }

    fn find_credential(
        &self,
        challenge: &NSURLAuthenticationChallenge,
    ) -> Option<Retained<NSURLCredential>> {
        if self.0.borrow().is_empty() {
            return None;
        }
        let (server, trust) = read_challenge(challenge)?;
        let certificate = find_certificate_of_website(&trust)?;
        // SAFETY: It only reads the certificate.
        let bytes = unsafe { certificate.data() }.to_vec();
        self.find(&server, &bytes)?;
        // SAFETY: The method has these types in Apple's headers.
        unsafe { msg_send![NSURLCredential::class(), credentialForTrust: &*trust] }
    }
}

/// Which server wants to be trusted. `None` if this is about something else, such as a password.
fn read_challenge(
    challenge: &NSURLAuthenticationChallenge,
) -> Option<(Server, Retained<SecTrust>)> {
    // SAFETY: These methods have these types in Apple's headers. The first is a constant.
    unsafe {
        let space: *mut AnyObject = ask_stand_in(challenge, sel!(protectionSpace));
        let space = Retained::retain(space)?;
        let method: *mut NSString = ask_stand_in(&space, sel!(authenticationMethod));
        if *Retained::retain(method)? != *NSURLAuthenticationMethodServerTrust {
            return None;
        }
        let host: *mut NSString = ask_stand_in(&space, sel!(host));
        let server = Server {
            host: Retained::retain(host)?.to_string().to_lowercase(),
            port: ask_stand_in(&space, sel!(port)),
        };
        let trust: *mut SecTrust = ask_stand_in(&space, sel!(serverTrust));
        Some((server, Retained::retain(trust)?))
    }
}

/// WebKit's challenge only passes messages on to the real one. `msg_send!` looks for the method
/// first in debug builds, doesn't find it, and stops the browser. So this doesn't look.
///
/// # Safety
///
/// The object must understand the message, which takes nothing and returns this type: a pointer
/// or an integer.
unsafe fn ask_stand_in<Answer>(stand_in: &AnyObject, message: Sel) -> Answer {
    type Send<Answer> = unsafe extern "C-unwind" fn(*const AnyObject, Sel) -> Answer;
    // SAFETY: The caller promises that these are its types.
    unsafe {
        let send: Send<Answer> =
            mem::transmute(objc2::ffi::objc_msgSend as unsafe extern "C-unwind" fn());
        send(stand_in, message)
    }
}

/// Reads the certificate of a page only when it is another one, because pages are asked often.
#[derive(Default)]
pub(super) struct CertificateReader {
    last: RefCell<Option<(Retained<SecTrust>, ShownCertificate)>>,
}

impl CertificateReader {
    /// WebKit only shows a page if macOS trusts its certificate, or if you accepted it.
    pub fn read(
        &self,
        trust: Retained<SecTrust>,
        server: Server,
        accepted: &AcceptedCertificates,
    ) -> Option<Certificate> {
        let mut last = self.last.borrow_mut();
        let is_known = last
            .as_ref()
            .is_some_and(|(known, shown)| ptr::eq(&**known, &*trust) && shown.server == server);
        if !is_known {
            let shown = ShownCertificate::read(&trust, server)?;
            *last = Some((trust, shown));
        }
        let (_, shown) = last.as_ref()?;
        let accepted = accepted.find(&shown.server, &shown.bytes);
        Some(accepted.map_or_else(|| shown.certificate.clone(), |it| it.certificate))
    }
}

/// The first is the website's own. The others vouch for it.
fn find_certificate_of_website(trust: &SecTrust) -> Option<CFRetained<SecCertificate>> {
    // SAFETY: It is a list of certificates.
    unsafe {
        let chain = trust.certificate_chain()?;
        CFRetained::cast_unchecked::<CFArray<SecCertificate>>(chain).get(0)
    }
}

/// `None` if macOS trusts it after all.
fn find_problem(trust: &SecTrust) -> Option<CertificateProblem> {
    let mut error: *mut CFError = ptr::null_mut();
    // SAFETY: The pointer is valid. If macOS writes an error there, it is ours to release.
    let (is_trusted, error) = unsafe {
        let is_trusted = trust.evaluate_with_error(&mut error);
        (
            is_trusted,
            NonNull::new(error).map(|error| CFRetained::from_raw(error)),
        )
    };
    let code = error.map_or(0, |error| error.code());
    (!is_trusted).then(|| name_problem(code))
}

fn name_problem(code: isize) -> CertificateProblem {
    let known = [
        (errSecCertificateExpired, CertificateProblem::Expired),
        (
            errSecCertificateNotValidYet,
            CertificateProblem::NotYetValid,
        ),
        (errSecHostNameMismatch, CertificateProblem::WrongWebsite),
        (errSecNotTrusted, CertificateProblem::NotTrusted),
        (errSecCreateChainFailed, CertificateProblem::NotTrusted),
        (errSecCertificateRevoked, CertificateProblem::Revoked),
    ];
    let mut known = known.into_iter();
    known
        .find(|(known, _)| isize::try_from(*known) == Ok(code))
        .map_or(CertificateProblem::Other, |(_, problem)| problem)
}

fn describe_certificate(certificate: &SecCertificate) -> Certificate {
    // SAFETY: These are constants, and `values` reads only the certificate.
    let (summary, values) = unsafe {
        let keys: [&CFString; 4] = [
            kSecOIDX509V1IssuerName,
            kSecOIDX509V1ValidityNotBefore,
            kSecOIDX509V1ValidityNotAfter,
            kSecOIDSubjectAltName,
        ];
        let keys = CFArray::from_objects(&keys);
        let values = certificate.values(Some((*keys).as_ref()), ptr::null_mut());
        (certificate.subject_summary(), values)
    };
    let find = |key: &CFString| {
        let field = read_field(values.as_deref()?, key)?;
        // SAFETY: This is a constant.
        read_field(field.downcast_ref::<CFDictionary>()?, unsafe {
            kSecPropertyKeyValue
        })
    };
    let find_time = |key: &CFString| {
        let seconds = find(key)?.downcast_ref::<CFNumber>()?.as_f64()?;
        let since_1970 = Duration::try_from_secs_f64(seconds + SECONDS_BEFORE_2001).ok()?;
        UNIX_EPOCH.checked_add(since_1970)
    };
    // SAFETY: These are constants.
    let (issuer, before, after, names, common_name, organization) = unsafe {
        (
            find(kSecOIDX509V1IssuerName),
            find_time(kSecOIDX509V1ValidityNotBefore),
            find_time(kSecOIDX509V1ValidityNotAfter),
            find(kSecOIDSubjectAltName),
            kSecOIDCommonName.to_string(),
            kSecOIDOrganizationName.to_string(),
        )
    };
    let issuer = list_labeled_texts(issuer.as_deref());
    let find_in_issuer = |wanted: &str| {
        let mut parts = issuer.iter();
        parts
            .find(|(label, _)| label == wanted)
            .map(|(_, text)| text.clone())
    };
    let names = list_labeled_texts(names.as_deref()).into_iter();
    Certificate {
        problem: None,
        issued_to: summary
            .map(|summary| summary.to_string())
            .unwrap_or_default(),
        // `R12` says less than `Let's Encrypt`.
        issued_by: find_in_issuer(&organization)
            .or_else(|| find_in_issuer(&common_name))
            .unwrap_or_default(),
        websites: names
            .filter(|(label, _)| ["DNS Name", "IP Address"].contains(&&**label))
            .map(|(_, website)| website)
            .collect(),
        valid_from: before,
        valid_until: after,
    }
}

fn read_field(fields: &CFDictionary, key: &CFString) -> Option<CFRetained<CFType>> {
    // SAFETY: The keys of the dictionaries of `SecCertificateCopyValues` are texts.
    let fields = unsafe { &*ptr::from_ref(fields).cast::<CFDictionary<CFString, CFType>>() };
    fields.get(key)
}

/// A field with several parts, each with a label. Leaves out what isn't text.
fn list_labeled_texts(parts: Option<&CFType>) -> Vec<(String, String)> {
    let Some(parts) = parts.and_then(|parts| parts.downcast_ref::<CFArray>()) else {
        return Vec::new();
    };
    // SAFETY: Everything in a list of `SecCertificateCopyValues` is an object, and these are
    // constants.
    let (parts, label, value) = unsafe {
        (
            &*ptr::from_ref(parts).cast::<CFArray<CFType>>(),
            kSecPropertyKeyLabel,
            kSecPropertyKeyValue,
        )
    };
    let read = |part: CFRetained<CFType>| {
        let part = part.downcast_ref::<CFDictionary>()?;
        let read_text = |key| {
            let text = read_field(part, key)?;
            Some(text.downcast_ref::<CFString>()?.to_string())
        };
        Some((read_text(label)?, read_text(value)?))
    };
    parts.iter().filter_map(read).collect()
}

/// In words, such as `8 days ago`.
pub(super) fn describe_time_since(time: SystemTime, now: SystemTime) -> String {
    let days = now.duration_since(time).unwrap_or_default().as_secs() / (24 * 60 * 60);
    match days {
        0 => "today".into(),
        1 => "yesterday".into(),
        days => format!("{days} days ago"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use objc2_core_foundation::CFData;

    fn time(seconds_since_1970: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(seconds_since_1970)
    }

    fn shown_by(host: &str, port: isize, bytes: &[u8]) -> ShownCertificate {
        ShownCertificate {
            server: Server {
                host: host.into(),
                port,
            },
            certificate: Certificate {
                problem: Some(CertificateProblem::Expired),
                issued_to: host.into(),
                issued_by: String::new(),
                websites: Vec::new(),
                valid_from: None,
                valid_until: None,
            },
            bytes: bytes.into(),
        }
    }

    #[test]
    fn a_certificate_is_described() {
        let bytes = CFData::from_bytes(include_bytes!("expired_certificate_of_tests.der"));
        let certificate = unsafe { SecCertificate::with_data(None, &bytes) }.unwrap();
        let expected = Certificate {
            problem: None,
            issued_to: "127.0.0.1".into(),
            issued_by: "Describe tests".into(),
            websites: vec!["127.0.0.1".into(), "localhost".into()],
            // The whole of January 2024.
            valid_from: Some(time(1_704_067_200)),
            valid_until: Some(time(1_706_745_600)),
        };
        assert_eq!(describe_certificate(&certificate), expected);
    }

    #[test]
    fn only_the_same_certificate_of_the_same_server_is_accepted() {
        let accepted = AcceptedCertificates::default();
        let shown = shown_by("dev.example", 443, b"first");
        accepted.accept(shown.clone());
        assert_eq!(accepted.find(&shown.server, b"first"), Some(shown.clone()));
        assert_eq!(accepted.find(&shown.server, b"second"), None);
        for (host, port) in [("dev.example", 8443), ("other.example", 443)] {
            let other = shown_by(host, port, b"first");
            assert_eq!(accepted.find(&other.server, b"first"), None);
        }
        // A new one takes the place of the old one.
        accepted.accept(shown_by("dev.example", 443, b"second"));
        assert_eq!(accepted.find(&shown.server, b"first"), None);
    }

    #[test]
    fn a_server_is_a_host_and_a_port_with_encryption() {
        let at = |url: &str| Server::at(&NSURL::URLWithString(&NSString::from_str(url)).unwrap());
        let expected = Some(shown_by("dev.example", 443, b"").server);
        assert_eq!(at("https://Dev.Example/path"), expected);
        assert_eq!(at("https://dev.example:443/"), expected);
        assert_ne!(at("https://dev.example:8443/"), expected);
        assert_eq!(at("http://dev.example/"), None);
    }

    #[test]
    fn the_errors_of_macos_have_a_problem() {
        for (code, problem) in [
            (-67818, CertificateProblem::Expired),
            (-67602, CertificateProblem::WrongWebsite),
            (-67843, CertificateProblem::NotTrusted),
            (-67820, CertificateProblem::Revoked),
            (0, CertificateProblem::Other),
        ] {
            assert_eq!(name_problem(code), problem, "{code}");
        }
    }

    #[test]
    fn days_are_counted() {
        const DAY: u64 = 24 * 60 * 60;
        let now = time(100 * DAY);
        assert_eq!(describe_time_since(time(100 * DAY - 60), now), "today");
        assert_eq!(describe_time_since(time(99 * DAY), now), "yesterday");
        assert_eq!(describe_time_since(time(92 * DAY), now), "8 days ago");
    }
}
