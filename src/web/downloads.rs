//! Saves files in your Downloads folder. A download goes on when its page closes.

use block2::DynBlock;
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject},
};
use objc2_foundation::{
    NSData, NSDictionary, NSError, NSHTTPURLResponse, NSString, NSURL,
    NSURLQuarantinePropertiesKey, NSURLResponse, ns_string,
};
use objc2_web_kit::{
    WKDownload, WKDownloadDelegate, WKNavigationResponse, WKNavigationResponsePolicy,
};
use std::{
    cell::RefCell,
    fs,
    path::{Path, PathBuf},
    ptr,
};

/// Longer names don't fit in macOS, which allows 255 bytes. This leaves room for a number.
const MOST_BYTES_IN_A_NAME: usize = 200;

/// Whether to show what a website sent, or to save it.
pub(super) fn decide_about_response(answer: &WKNavigationResponse) -> WKNavigationResponsePolicy {
    // SAFETY: We are on the main thread.
    let (can_show, response) = unsafe { (answer.canShowMIMEType(), answer.response()) };
    let wants_to_be_saved = response
        .downcast_ref::<NSHTTPURLResponse>()
        .is_some_and(|it| {
            let says = it.valueForHTTPHeaderField(ns_string!("Content-Disposition"));
            says.is_some_and(|says| is_for_saving(&says.to_string()))
        });
    match can_show && !wants_to_be_saved {
        true => WKNavigationResponsePolicy::Allow,
        false => WKNavigationResponsePolicy::Download,
    }
}

fn is_for_saving(content_disposition: &str) -> bool {
    let kind = content_disposition.split(';').next().unwrap_or_default();
    kind.trim().eq_ignore_ascii_case("attachment")
}

pub(super) struct RunningDownload {
    /// WebKit may forget it otherwise, once its page has closed.
    download: Retained<WKDownload>,
    /// `None` until the website has said what it is called.
    file: Option<PathBuf>,
}

pub(super) struct DownloadsState {
    running: RefCell<Vec<RunningDownload>>,
}

define_class!(
    /// Takes care of every download, of all pages.
    // SAFETY: NSObject has no subclassing requirements, and this type doesn't implement
    // `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = DownloadsState]
    pub(super) struct Downloads;

    unsafe impl NSObjectProtocol for Downloads {}

    // SAFETY: WebKit calls these on the main thread.
    #[allow(non_snake_case)]
    unsafe impl WKDownloadDelegate for Downloads {
        #[unsafe(method(download:decideDestinationUsingResponse:suggestedFilename:completionHandler:))]
        fn download_decideDestinationUsingResponse_suggestedFilename_completionHandler(
            &self,
            download: &WKDownload,
            _response: &NSURLResponse,
            suggested_name: &NSString,
            completion_handler: &DynBlock<dyn Fn(*mut NSURL)>,
        ) {
            let file = self.choose_file(&suggested_name.to_string());
            let url = file.as_ref().and_then(NSURL::from_file_path);
            let Some(url) = url else {
                eprintln!("could not download {suggested_name}: there is no Downloads folder");
                // This cancels it.
                return completion_handler.call((ptr::null_mut(),));
            };
            for running in self.ivars().running.borrow_mut().iter_mut() {
                if ptr::eq(&*running.download, download) {
                    running.file = file.clone();
                }
            }
            completion_handler.call((Retained::as_ptr(&url).cast_mut(),));
        }

        #[unsafe(method(downloadDidFinish:))]
        fn downloadDidFinish(&self, download: &WKDownload) {
            if let Some(file) = self.forget(download) {
                mark_as_downloaded(&file);
            }
        }

        #[unsafe(method(download:didFailWithError:resumeData:))]
        fn download_didFailWithError_resumeData(
            &self,
            download: &WKDownload,
            error: &NSError,
            _resume_data: Option<&NSData>,
        ) {
            let problem = error.localizedDescription();
            match self.forget(download) {
                Some(file) => {
                    eprintln!("could not download {}: {problem}", file.display());
                    // Half a file looks like a whole one.
                    fs::remove_file(file).ok();
                }
                None => eprintln!("could not download a file: {problem}"),
            }
        }
    }
);

impl Downloads {
    pub fn new(main_thread: MainThreadMarker) -> Retained<Self> {
        let downloads = Self::alloc(main_thread).set_ivars(DownloadsState {
            running: RefCell::default(),
        });
        // SAFETY: This is NSObject's initializer.
        unsafe { msg_send![super(downloads), init] }
    }

    pub fn take_care_of(&self, download: &WKDownload) {
        // SAFETY: We are on the main thread, and the browser keeps this object for as long as
        // there are pages.
        unsafe { download.setDelegate(Some(ProtocolObject::from_ref(self))) };
        self.ivars().running.borrow_mut().push(RunningDownload {
            download: objc2::Message::retain(download),
            file: None,
        });
    }

    fn choose_file(&self, suggested_name: &str) -> Option<PathBuf> {
        let folder = Path::new(&std::env::var_os("HOME")?).join("Downloads");
        fs::create_dir_all(&folder).ok()?;
        let running = self.ivars().running.borrow();
        let is_taken = |file: &Path| {
            let is_coming = running.iter().any(|it| it.file.as_deref() == Some(file));
            // Also a link that leads nowhere.
            is_coming || file.symlink_metadata().is_ok()
        };
        Some(find_free_name(&folder, suggested_name, is_taken))
    }

    fn forget(&self, download: &WKDownload) -> Option<PathBuf> {
        let mut running = self.ivars().running.borrow_mut();
        let place = running
            .iter()
            .position(|it| ptr::eq(&*it.download, download))?;
        running.remove(place).file
    }
}

/// `report.pdf`, or `report 2.pdf` if that is taken, as Finder does.
fn find_free_name(folder: &Path, suggested: &str, is_taken: impl Fn(&Path) -> bool) -> PathBuf {
    let name = make_safe_name(suggested);
    let (start, ending) = match name.rfind('.') {
        Some(dot) if dot > 0 => name.split_at(dot),
        _ => (&*name, ""),
    };
    let names = (2..).map(|number| folder.join(format!("{start} {number}{ending}")));
    let mut names = std::iter::once(folder.join(&name)).chain(names);
    names
        .find(|file| !is_taken(file))
        .expect("there is always another number")
}

/// A website chooses the name. It must stay in the folder, and be seen there.
fn make_safe_name(suggested: &str) -> String {
    let readable = suggested.chars().map(|character| match character {
        '/' | ':' | '\\' => '-',
        other => other,
    });
    let readable: String = readable
        .filter(|character| !character.is_control())
        .collect();
    let name = readable.trim().trim_start_matches('.').trim_start();
    if name.is_empty() {
        return "download".into();
    }
    if name.len() <= MOST_BYTES_IN_A_NAME {
        return name.into();
    }
    // The ending says what opens it.
    let ending = name.rfind('.').map(|dot| &name[dot..]);
    let ending = ending
        .filter(|ending| ending.len() <= 20)
        .unwrap_or_default();
    let mut start = MOST_BYTES_IN_A_NAME - ending.len();
    while !name.is_char_boundary(start) {
        start -= 1;
    }
    format!("{}{ending}", &name[..start])
}

/// So that macOS checks a program from the internet before it opens it.
fn mark_as_downloaded(file: &Path) {
    let Some(url) = NSURL::from_file_path(file) else {
        return;
    };
    // These are `kLSQuarantineTypeKey`, `kLSQuarantineTypeWebDownload` and
    // `kLSQuarantineAgentNameKey` in Apple's headers.
    let details = NSDictionary::from_slices(
        &[
            ns_string!("LSQuarantineType"),
            ns_string!("LSQuarantineAgentName"),
        ],
        &[
            ns_string!("LSQuarantineTypeWebDownload"),
            ns_string!("change-browse"),
        ],
    );
    let details: &AnyObject = details.as_ref();
    // SAFETY: The value has the type that this key needs.
    let marked =
        unsafe { url.setResourceValue_forKey_error(Some(details), NSURLQuarantinePropertiesKey) };
    if let Err(error) = marked {
        eprintln!("could not mark {} as downloaded: {error}", file.display());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_stays_in_the_folder_and_can_be_seen() {
        for (suggested, expected) in [
            ("report.pdf", "report.pdf"),
            ("../../.zshrc", "-..-.zshrc"),
            (".zshrc", "zshrc"),
            ("a/b:c\\d\n.txt", "a-b-c-d.txt"),
            ("...", "download"),
            ("", "download"),
        ] {
            assert_eq!(make_safe_name(suggested), expected);
        }
        let long = make_safe_name(&format!("{}.pdf", "ö".repeat(500)));
        assert!(long.len() <= MOST_BYTES_IN_A_NAME && long.ends_with("ö.pdf"));
    }

    #[test]
    fn a_file_is_never_replaced() {
        let taken = ["/d/a.pdf", "/d/a 2.pdf", "/d/b"].map(PathBuf::from);
        let choose =
            |name| find_free_name(Path::new("/d"), name, |it| taken.iter().any(|t| t == it));
        assert_eq!(choose("a.pdf"), Path::new("/d/a 3.pdf"));
        assert_eq!(choose("b"), Path::new("/d/b 2"));
        assert_eq!(choose("c.tar.gz"), Path::new("/d/c.tar.gz"));
    }

    #[test]
    fn only_attachments_are_for_saving() {
        assert!(is_for_saving("attachment; filename=\"a.txt\""));
        assert!(is_for_saving(" Attachment"));
        assert!(!is_for_saving("inline; filename=\"attachment\""));
    }
}
