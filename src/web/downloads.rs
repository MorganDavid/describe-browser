//! Does what the downloads box asks, with WebKit. It only reports, and never decides where a
//! file goes. A download goes on when its page closes.

use super::certificates::AcceptedCertificates;
use crate::{
    downloads::{ComingFile, FileEvent, FileTransfer},
    tabs::TabId,
};
use block2::{DynBlock, RcBlock};
use futures::channel::mpsc::UnboundedSender;
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{NSObject, NSObjectProtocol, ProtocolObject},
};
use objc2_foundation::{
    NSData, NSError, NSHTTPURLResponse, NSProgressReporting as _, NSString, NSURL,
    NSURLAuthenticationChallenge, NSURLCredential, NSURLResponse,
    NSURLSessionAuthChallengeDisposition, ns_string,
};
use objc2_web_kit::{
    WKDownload, WKDownloadDelegate, WKNavigationResponse, WKNavigationResponsePolicy,
};
use std::{
    cell::{Cell, RefCell},
    path::Path,
    ptr,
};
use uuid::Uuid;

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

struct RunningDownload {
    id: Uuid,
    /// Where it came from.
    tab: TabId,
    /// WebKit may forget it otherwise, once its page has closed.
    download: Retained<WKDownload>,
}

pub(super) struct DownloadsState {
    events: UnboundedSender<FileEvent>,
    accepted_certificates: AcceptedCertificates,
    running: RefCell<Vec<RunningDownload>>,
}

define_class!(
    /// Hears about every download, of all pages.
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
            response: &NSURLResponse,
            suggested_name: &NSString,
            completion_handler: &DynBlock<PlaceHandler>,
        ) {
            let transfer = WaitingTransfer {
                id: Uuid::now_v7(),
                downloads: objc2::Message::retain(self),
                download: objc2::Message::retain(download),
                place_handler: Cell::new(Some(completion_handler.copy())),
            };
            let mut running = self.ivars().running.borrow_mut();
            let known = running
                .iter_mut()
                .find(|it| ptr::eq(&*it.download, download));
            let Some(known) = known else {
                drop(running);
                return; // Dropping it refuses the file.
            };
            known.id = transfer.id;
            let tab = known.tab;
            drop(running);
            // SAFETY: We are on the main thread.
            let asked_for = unsafe { download.originalRequest() }.and_then(|it| it.URL());
            let url = asked_for.or_else(|| response.URL());
            self.send(FileEvent::Coming(ComingFile {
                id: transfer.id,
                tab,
                url: url
                    .and_then(|url| url.absoluteString())
                    .map(|url| url.to_string())
                    .unwrap_or_default(),
                suggested_name: suggested_name.to_string(),
                // It is -1 if the website doesn't say.
                bytes: response.expectedContentLength().try_into().ok(),
                transfer: Box::new(transfer),
            }));
        }

        /// If you went on to a website although its certificate isn't trusted, its files come too.
        #[unsafe(method(download:didReceiveAuthenticationChallenge:completionHandler:))]
        fn download_didReceiveAuthenticationChallenge_completionHandler(
            &self,
            _download: &WKDownload,
            challenge: &NSURLAuthenticationChallenge,
            completion_handler: &DynBlock<
                dyn Fn(NSURLSessionAuthChallengeDisposition, *mut NSURLCredential),
            >,
        ) {
            let accepted = &self.ivars().accepted_certificates;
            accepted.answer(challenge, &|how, credential| {
                completion_handler.call((how, credential));
            });
        }

        #[unsafe(method(downloadDidFinish:))]
        fn downloadDidFinish(&self, download: &WKDownload) {
            if let Some(id) = self.forget(download) {
                self.send(FileEvent::Complete { id });
            }
        }

        #[unsafe(method(download:didFailWithError:resumeData:))]
        fn download_didFailWithError_resumeData(
            &self,
            download: &WKDownload,
            error: &NSError,
            _resume_data: Option<&NSData>,
        ) {
            // Also called for a file that we refused, but that one is forgotten already.
            if let Some(id) = self.forget(download) {
                let problem = error.localizedDescription().to_string();
                self.send(FileEvent::Broken { id, problem });
            }
        }
    }
);

impl Downloads {
    pub fn new(
        events: UnboundedSender<FileEvent>,
        accepted_certificates: AcceptedCertificates,
        main_thread: MainThreadMarker,
    ) -> Retained<Self> {
        let downloads = Self::alloc(main_thread).set_ivars(DownloadsState {
            events,
            accepted_certificates,
            running: RefCell::default(),
        });
        // SAFETY: This is NSObject's initializer.
        unsafe { msg_send![super(downloads), init] }
    }

    pub fn take_care_of(&self, download: &WKDownload, tab: TabId) {
        // SAFETY: We are on the main thread, and the browser keeps this object for as long as
        // there are pages.
        unsafe { download.setDelegate(Some(ProtocolObject::from_ref(self))) };
        self.ivars().running.borrow_mut().push(RunningDownload {
            id: Uuid::now_v7(),
            tab,
            download: objc2::Message::retain(download),
        });
    }

    fn forget(&self, download: &WKDownload) -> Option<Uuid> {
        let mut running = self.ivars().running.borrow_mut();
        let place = running
            .iter()
            .position(|it| ptr::eq(&*it.download, download))?;
        Some(running.remove(place).id)
    }

    fn send(&self, event: FileEvent) {
        // This fails only while the window is closing.
        self.ivars().events.unbounded_send(event).ok();
    }
}

type PlaceHandler = dyn Fn(*mut NSURL);

/// WebKit must get an answer about the place exactly once, or it stops the whole browser.
struct WaitingTransfer {
    id: Uuid,
    downloads: Retained<Downloads>,
    download: Retained<WKDownload>,
    place_handler: Cell<Option<RcBlock<PlaceHandler>>>,
}

impl FileTransfer for WaitingTransfer {
    fn save_to(&self, file: &Path) {
        // Without an address, it is refused when this is dropped.
        if let Some(url) = NSURL::from_file_path(file)
            && let Some(handler) = self.place_handler.take()
        {
            handler.call((Retained::as_ptr(&url).cast_mut(),));
        }
    }

    fn received_bytes(&self) -> u64 {
        let received = self.download.progress().completedUnitCount();
        received.try_into().unwrap_or(0)
    }
}

impl Drop for WaitingTransfer {
    fn drop(&mut self) {
        let was_running = self.downloads.forget(&self.download).is_some();
        match self.place_handler.take() {
            Some(handler) => handler.call((ptr::null_mut(),)),
            // SAFETY: We are on the main thread.
            None if was_running => unsafe { self.download.cancel(None) },
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_attachments_are_for_saving() {
        assert!(is_for_saving("attachment; filename=\"a.txt\""));
        assert!(is_for_saving(" Attachment"));
        assert!(!is_for_saving("inline; filename=\"attachment\""));
    }
}
