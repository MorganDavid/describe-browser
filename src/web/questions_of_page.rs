//! Turns what WebKit asks on behalf of a page into questions that don't mention WebKit, and
//! the answers back.

use crate::page_questions::{Asks, Devices, PageQuestion, WaitingAnswer};
use block2::DynBlock;
use objc2::runtime::Bool;
use objc2_foundation::{NSArray, NSString, NSURL};
use objc2_web_kit::{
    WKFrameInfo, WKMediaCaptureType, WKOpenPanelParameters, WKPermissionDecision, WKSecurityOrigin,
};
use std::ptr;

pub(super) fn describe_message(
    frame: &WKFrameInfo,
    message: &NSString,
    handler: &DynBlock<dyn Fn()>,
) -> PageQuestion {
    let handler = handler.copy();
    PageQuestion {
        site: name_site(&*unsafe { frame.securityOrigin() }),
        asks: Asks::ReadMessage {
            message: message.to_string(),
            answer: WaitingAnswer::new(move |()| handler.call(())),
        },
    }
}

pub(super) fn describe_yes_or_no(
    frame: &WKFrameInfo,
    message: &NSString,
    handler: &DynBlock<dyn Fn(Bool)>,
) -> PageQuestion {
    let handler = handler.copy();
    PageQuestion {
        site: name_site(&*unsafe { frame.securityOrigin() }),
        asks: Asks::Agree {
            message: message.to_string(),
            answer: WaitingAnswer::new(move |agrees| handler.call((Bool::new(agrees),))),
        },
    }
}

/// The page gets `null` if you cancel.
pub(super) fn describe_request_for_text(
    frame: &WKFrameInfo,
    message: &NSString,
    default_text: Option<&NSString>,
    handler: &DynBlock<dyn Fn(*mut NSString)>,
) -> PageQuestion {
    let handler = handler.copy();
    PageQuestion {
        site: name_site(&*unsafe { frame.securityOrigin() }),
        asks: Asks::TypeText {
            message: message.to_string(),
            default_text: default_text.map(NSString::to_string).unwrap_or_default(),
            answer: WaitingAnswer::new(move |text: Option<String>| match text {
                Some(text) => {
                    let text = NSString::from_str(&text);
                    handler.call((ptr::from_ref(&*text).cast_mut(),));
                }
                None => handler.call((ptr::null_mut(),)),
            }),
        },
    }
}

pub(super) fn describe_choice_of_files(
    frame: &WKFrameInfo,
    wanted: &WKOpenPanelParameters,
    handler: &DynBlock<dyn Fn(*mut NSArray<NSURL>)>,
) -> PageQuestion {
    let handler = handler.copy();
    PageQuestion {
        site: name_site(&*unsafe { frame.securityOrigin() }),
        asks: Asks::ChooseFiles {
            can_be_several: unsafe { wanted.allowsMultipleSelection() },
            can_be_folders: unsafe { wanted.allowsDirectories() },
            answer: WaitingAnswer::new(move |files: Vec<_>| {
                let files: Vec<_> = files.iter().filter_map(NSURL::from_file_path).collect();
                if files.is_empty() {
                    return handler.call((ptr::null_mut(),));
                }
                let files = NSArray::from_retained_slice(&files);
                handler.call((ptr::from_ref(&*files).cast_mut(),));
            }),
        },
    }
}

/// If the answer is yes, WebKit lets macOS ask whether the browser may use them.
pub(super) fn describe_wish_for_devices(
    origin: &WKSecurityOrigin,
    wanted: WKMediaCaptureType,
    handler: &DynBlock<dyn Fn(WKPermissionDecision)>,
) -> PageQuestion {
    let handler = handler.copy();
    PageQuestion {
        site: name_site(origin),
        asks: Asks::UseDevices {
            devices: match wanted {
                WKMediaCaptureType::Camera => Devices::Camera,
                WKMediaCaptureType::Microphone => Devices::Microphone,
                _ => Devices::CameraAndMicrophone,
            },
            answer: WaitingAnswer::new(move |may| {
                handler.call((match may {
                    true => WKPermissionDecision::Grant,
                    false => WKPermissionDecision::Deny,
                },));
            }),
        },
    }
}

/// The part that asks, which can be a frame of another website. With the port, if that is
/// unusual.
fn name_site(origin: &WKSecurityOrigin) -> String {
    let (host, port) = unsafe { (origin.host().to_string(), origin.port()) };
    match port {
        0 => host,
        port => format!("{host}:{port}"),
    }
}
