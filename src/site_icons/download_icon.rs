//! Downloads a picture, as a stranger: without cookies, logins, a `Referer` or anything saved. It
//! stops as soon as a file is too large, or it is sent on to a place that isn't allowed.

use crate::user_agent::USER_AGENT_THAT_WEBSITES_SEE;
use block2::DynBlock;
use futures::{FutureExt, channel::oneshot, future::LocalBoxFuture};
use objc2::{
    AllocAnyThread, DefinedClass, define_class, msg_send,
    rc::Retained,
    runtime::{NSObject, ProtocolObject},
};
use objc2_foundation::{
    NSData, NSError, NSHTTPURLResponse, NSMutableURLRequest, NSObjectProtocol, NSString, NSURL,
    NSURLRequest, NSURLResponse, NSURLSession, NSURLSessionConfiguration, NSURLSessionDataDelegate,
    NSURLSessionDataTask, NSURLSessionDelegate, NSURLSessionResponseDisposition, NSURLSessionTask,
    NSURLSessionTaskDelegate, ns_string,
};
use std::sync::{Arc, Mutex};
use url::Url;

const MOST_REDIRECTS: usize = 5;

/// Says whether a download may be sent on to this address, or why not. It is asked about every
/// redirect before anything is sent there, on a thread of the session.
pub type CheckRedirect = Arc<dyn Fn(&Url) -> Result<(), String> + Send + Sync>;

/// Gets pictures from websites. Tests have their own.
pub trait PictureDownloader {
    /// Stops when the future is dropped. The error is for people. The caller checks `address`,
    /// and this only the places that it leads to. An encrypted download always stays encrypted.
    fn download(
        &self,
        address: &str,
        most_bytes: usize,
        check_redirect: CheckRedirect,
    ) -> LocalBoxFuture<'static, Result<Vec<u8>, String>>;
}

/// The real one.
pub struct DownloadWithoutCookies;

impl PictureDownloader for DownloadWithoutCookies {
    fn download(
        &self,
        address: &str,
        most_bytes: usize,
        check_redirect: CheckRedirect,
    ) -> LocalBoxFuture<'static, Result<Vec<u8>, String>> {
        let (sender, answer) = oneshot::channel();
        let Some(url) = NSURL::URLWithString(&NSString::from_str(address)) else {
            return async { Err("not a valid address".into()) }.boxed_local();
        };
        let request = NSMutableURLRequest::requestWithURL(&url);
        request.setValue_forHTTPHeaderField(
            // What pages say too. Some websites refuse programs that they don't know.
            Some(&NSString::from_str(USER_AGENT_THAT_WEBSITES_SEE)),
            ns_string!("User-Agent"),
        );
        request.setValue_forHTTPHeaderField(Some(ns_string!("image/*")), ns_string!("Accept"));
        let receiver = Receiver::new(sender, most_bytes, check_redirect);
        // SAFETY: Without a queue, the session makes one of its own.
        let session = unsafe {
            NSURLSession::sessionWithConfiguration_delegate_delegateQueue(
                &configure_without_memory(),
                Some(ProtocolObject::from_ref(&*receiver)),
                None,
            )
        };
        session.dataTaskWithRequest(&request).resume();
        // From now on it stops by itself after this one, and lets go of the receiver.
        session.finishTasksAndInvalidate();
        let stop_when_dropped = StopWhenDropped(session);
        async move {
            let _stop_when_dropped = stop_when_dropped;
            let answer = answer.await;
            answer.unwrap_or_else(|_| Err("the download stopped".into()))
        }
        .boxed_local()
    }
}

fn configure_without_memory() -> Retained<NSURLSessionConfiguration> {
    let configuration = NSURLSessionConfiguration::ephemeralSessionConfiguration();
    configuration.setHTTPShouldSetCookies(false);
    configuration.setHTTPCookieStorage(None);
    configuration.setURLCredentialStorage(None);
    configuration.setURLCache(None);
    configuration
}

struct StopWhenDropped(Retained<NSURLSession>);

impl Drop for StopWhenDropped {
    fn drop(&mut self) {
        self.0.invalidateAndCancel(); // Does nothing if it was done.
    }
}

struct Received {
    /// `None` once there is an answer.
    sender: Option<oneshot::Sender<Result<Vec<u8>, String>>>,
    bytes: Vec<u8>,
    redirects: usize,
}

struct ReceiverState {
    most_bytes: usize,
    check_redirect: CheckRedirect,
    received: Mutex<Received>,
}

define_class!(
    /// Hears how one download goes, on a thread of the session.
    // SAFETY: NSObject has no subclassing requirements, and this type doesn't implement
    // `Drop`.
    #[unsafe(super(NSObject))]
    #[ivars = ReceiverState]
    struct Receiver;

    unsafe impl NSObjectProtocol for Receiver {}

    unsafe impl NSURLSessionDelegate for Receiver {}

    #[allow(non_snake_case)]
    unsafe impl NSURLSessionTaskDelegate for Receiver {
        #[unsafe(method(URLSession:task:willPerformHTTPRedirection:newRequest:completionHandler:))]
        fn URLSession_task_willPerformHTTPRedirection_newRequest_completionHandler(
            &self,
            _session: &NSURLSession,
            task: &NSURLSessionTask,
            _response: &NSHTTPURLResponse,
            request: &NSURLRequest,
            follow: &DynBlock<dyn Fn(*mut NSURLRequest)>,
        ) {
            let redirects = {
                let mut received = self.ivars().received.lock().unwrap();
                received.redirects += 1;
                received.redirects
            };
            let was_encrypted = task
                .originalRequest()
                .is_none_or(|first| is_encrypted(&first));
            let may_follow = match read_url(request) {
                _ if redirects > MOST_REDIRECTS => Err("it was sent on too often".into()),
                Some(url) if url.scheme() == "https" || !was_encrypted => {
                    (self.ivars().check_redirect)(&url)
                }
                _ => Err("it was sent on to a place that isn't allowed".into()),
            };
            let Err(problem) = may_follow else {
                return follow.call((ptr_of(request),));
            };
            self.answer(Err(problem));
            follow.call((std::ptr::null_mut(),));
        }

        #[unsafe(method(URLSession:task:didCompleteWithError:))]
        fn URLSession_task_didCompleteWithError(
            &self,
            _session: &NSURLSession,
            _task: &NSURLSessionTask,
            error: Option<&NSError>,
        ) {
            let bytes = std::mem::take(&mut self.ivars().received.lock().unwrap().bytes);
            self.answer(match error {
                Some(error) => Err(error.localizedDescription().to_string()),
                None => Ok(bytes),
            });
        }
    }

    #[allow(non_snake_case)]
    unsafe impl NSURLSessionDataDelegate for Receiver {
        #[unsafe(method(URLSession:dataTask:didReceiveResponse:completionHandler:))]
        fn URLSession_dataTask_didReceiveResponse_completionHandler(
            &self,
            _session: &NSURLSession,
            _task: &NSURLSessionDataTask,
            response: &NSURLResponse,
            go_on: &DynBlock<dyn Fn(NSURLSessionResponseDisposition)>,
        ) {
            let status = response.downcast_ref::<NSHTTPURLResponse>();
            let status = status.map_or(0, |response| response.statusCode());
            let expected = usize::try_from(response.expectedContentLength()).unwrap_or(0);
            let problem = match () {
                _ if !(200..300).contains(&status) => Some(format!("the answer was {status}")),
                _ if expected > self.ivars().most_bytes => Some(TOO_LARGE.into()),
                _ => None,
            };
            go_on.call((match problem {
                None => NSURLSessionResponseDisposition::Allow,
                Some(problem) => {
                    self.answer(Err(problem));
                    NSURLSessionResponseDisposition::Cancel
                }
            },));
        }

        #[unsafe(method(URLSession:dataTask:didReceiveData:))]
        fn URLSession_dataTask_didReceiveData(
            &self,
            _session: &NSURLSession,
            task: &NSURLSessionDataTask,
            data: &NSData,
        ) {
            let is_too_large = {
                let mut received = self.ivars().received.lock().unwrap();
                let size = received.bytes.len() + data.length();
                let is_too_large = size > self.ivars().most_bytes;
                if !is_too_large {
                    received.bytes.extend(data.to_vec());
                }
                is_too_large
            };
            if is_too_large {
                self.answer(Err(TOO_LARGE.into()));
                task.cancel();
            }
        }
    }
);

const TOO_LARGE: &str = "the file is too large";

impl Receiver {
    fn new(
        sender: oneshot::Sender<Result<Vec<u8>, String>>,
        most_bytes: usize,
        check_redirect: CheckRedirect,
    ) -> Retained<Self> {
        let received = Mutex::new(Received {
            sender: Some(sender),
            bytes: Vec::new(),
            redirects: 0,
        });
        let receiver = Self::alloc().set_ivars(ReceiverState {
            most_bytes,
            check_redirect,
            received,
        });
        // SAFETY: This is NSObject's initializer.
        unsafe { msg_send![super(receiver), init] }
    }

    /// Only the first one counts.
    fn answer(&self, answer: Result<Vec<u8>, String>) {
        if let Some(sender) = self.ivars().received.lock().unwrap().sender.take() {
            sender.send(answer).ok(); // Nobody may be waiting any more.
        }
    }
}

fn ptr_of(request: &NSURLRequest) -> *mut NSURLRequest {
    std::ptr::from_ref(request).cast_mut()
}

fn read_url(request: &NSURLRequest) -> Option<Url> {
    let address = request.URL()?.absoluteString()?;
    Url::parse(&address.to_string()).ok()
}

fn is_encrypted(request: &NSURLRequest) -> bool {
    read_url(request).is_some_and(|url| url.scheme() == "https")
}

/// With the real network code, and a website on this Mac.
#[cfg(test)]
mod tests {
    use super::*;
    use futures::executor::block_on;
    use std::{
        io::{BufRead, BufReader, Write},
        net::TcpListener,
        thread,
    };

    const MOST_BYTES: usize = 10_000;

    /// Answers every address, and keeps what was asked.
    fn open_website() -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let home = format!("http://{}", listener.local_addr().unwrap());
        let asked = Arc::new(Mutex::new(Vec::new()));
        let heard = asked.clone();
        thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let lines = BufReader::new(stream.try_clone().unwrap()).lines();
                let lines = lines.map_while(Result::ok);
                let lines: Vec<_> = lines.take_while(|line| !line.is_empty()).collect();
                let Some(first) = lines.first() else { continue };
                let address = first.split(' ').nth(1).unwrap().to_string();
                let redirect = address.strip_prefix("/redirect/").map(|left| {
                    let left: usize = left.parse().unwrap();
                    match left {
                        0 => "/icon".into(),
                        left => format!("/redirect/{}", left - 1),
                    }
                });
                let answer = match (&*address, redirect) {
                    (_, Some(to)) => format!("302 Found\r\nLocation: {to}\r\n\r\n"),
                    ("/to-the-internet", _) => {
                        "302 Found\r\nLocation: http://a.invalid/\r\n\r\n".into()
                    }
                    ("/to-a-secret", _) => "302 Found\r\nLocation: /secret\r\n\r\n".into(),
                    ("/icon", _) => "200 OK\r\nSet-Cookie: who=you\r\n\r\npicture".into(),
                    ("/says-large", _) => format!(
                        "200 OK\r\nContent-Length: 10001\r\n\r\n{}",
                        "x".repeat(MOST_BYTES + 1)
                    ),
                    ("/is-large", _) => format!("200 OK\r\n\r\n{}", "x".repeat(MOST_BYTES + 1)),
                    ("/needs-login", _) => {
                        "401 No\r\nWWW-Authenticate: Basic\r\nContent-Length: 0\r\n\r\n".into()
                    }
                    _ => "404 Not Found\r\nContent-Length: 4\r\n\r\nnone".into(),
                };
                heard.lock().unwrap().push(lines.join("\n"));
                write!(stream, "HTTP/1.1 {answer}").ok();
            }
        });
        (home, asked)
    }

    #[test]
    fn it_downloads_as_a_stranger_and_not_too_much() {
        let (home, asked) = open_website();
        let download = |address: &str| {
            let address = format!("{home}{address}");
            let only_this_mac: CheckRedirect = Arc::new(|url| match url.host_str() {
                Some("127.0.0.1") if url.path() != "/secret" => Ok(()),
                _ => Err(format!("{url} isn't allowed")),
            });
            block_on(DownloadWithoutCookies.download(&address, MOST_BYTES, only_this_mac))
        };
        for address in ["/icon", "/icon", "/redirect/4"] {
            assert_eq!(download(address).unwrap(), b"picture", "{address}");
        }
        // Not what macOS would send by itself, which names the app and CFNetwork.
        let says_who_we_are = format!("user-agent: {USER_AGENT_THAT_WEBSITES_SEE}");
        for asked in asked.lock().unwrap().iter() {
            let asked = asked.to_lowercase();
            assert!(!asked.contains("cookie"), "{asked}");
            assert!(!asked.contains("referer"), "{asked}");
            let is_ours = |line: &str| line == says_who_we_are.to_lowercase();
            assert!(asked.lines().any(is_ours), "{asked}");
        }
        for (address, problem) in [
            ("/says-large", TOO_LARGE),
            ("/is-large", TOO_LARGE),
            ("/redirect/5", "sent on too often"),
            ("/to-the-internet", "http://a.invalid/ isn't allowed"),
            ("/to-a-secret", "/secret isn't allowed"),
            ("/missing", "404"),
            ("/needs-login", "401"),
        ] {
            let error = download(address).unwrap_err();
            assert!(error.contains(problem), "{address}: {error}");
        }
        // Not even asked for.
        let asked = asked.lock().unwrap();
        assert!(!asked.iter().any(|asked| asked.contains("GET /secret")));
    }
}
