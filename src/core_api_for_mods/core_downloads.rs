//! `core/downloads`: the files that are being downloaded now, for a view that lists them.
//! Data mods don't have it, or their queries would run again at every bit of progress.

use super::{Caller, milliseconds, read_types_inside_module, with_app};
use crate::{
    downloads::{Download, Downloads, RunningDownload},
    reactivity::{Key, read},
};
use gpui::{App, Entity};
use gpui_shell::{HostError, HostModule, HostObject, HostValue};
use std::path::Path;
use uuid::Uuid;

const TYPES_FOR_CORE_DOWNLOADS: &str = include_str!("../../types/core-downloads.d.ts");

pub(super) fn make_core_downloads(caller: Caller) -> HostModule {
    HostModule::new("core/downloads")
        .declarations(read_types_inside_module(TYPES_FOR_CORE_DOWNLOADS))
        .function("getRunningDownloads", {
            let caller = caller.clone();
            move |_| {
                with_app(|cx| {
                    read(Key::Downloads);
                    let downloads = caller.find_downloads()?.read(cx);
                    let running = downloads.running().map(describe_running_download);
                    Ok(running.collect::<Vec<HostValue>>().into())
                })
            }
        })
        .function("cancelDownload", {
            let caller = caller.clone();
            move |arguments| {
                caller.refuse_while_only_reading("cancelDownload")?;
                let text = arguments.string(0)?;
                let id = Uuid::parse_str(text).map_err(|_| {
                    HostError::new(format!(
                        "cancelDownload() needs the `id` of a download, but got {text:?}"
                    ))
                })?;
                caller.change_downloads(move |downloads, cx| {
                    downloads.update(cx, |downloads, cx| downloads.cancel(id, cx));
                })
            }
        })
        .function("showFileInFinder", move |arguments| {
            caller.refuse_while_only_reading("showFileInFinder")?;
            let text = arguments.string(0)?;
            let file = Path::new(text);
            if !file.is_absolute() {
                return Err(HostError::new(format!(
                    "showFileInFinder() needs the full path of a file, but got {text:?}"
                )));
            }
            if file.symlink_metadata().is_err() {
                return Err(HostError::new(format!("{text} isn't there any more")));
            }
            let file = file.to_path_buf();
            caller.change_downloads(move |downloads, cx| {
                downloads.read(cx).show_in_finder(&file, cx);
            })
        })
}

impl Caller {
    fn find_downloads(&self) -> Result<Entity<Downloads>, HostError> {
        let downloads = self.downloads.upgrade();
        downloads.ok_or_else(|| HostError::new("the browser is closing"))
    }

    /// Runs just after the click.
    fn change_downloads(
        &self,
        act: impl FnOnce(Entity<Downloads>, &mut App) + 'static,
    ) -> gpui_shell::HostResult {
        let downloads = self.find_downloads()?;
        with_app(|cx| {
            cx.defer(move |cx| act(downloads, cx));
            Ok(HostValue::Null)
        })
    }
}

fn describe_running_download(running: RunningDownload) -> HostValue {
    describe_download(running.download)
        .field("receivedBytes", running.received_bytes as f64)
        .into()
}

pub(super) fn describe_download(download: &Download) -> HostObject {
    HostObject::new()
        .field("id", download.id.to_string())
        .field("tabId", download.tab.to_string())
        .field("fileName", download.file_name.as_str())
        .field("file", download.file.to_string_lossy().into_owned())
        .field("url", download.url.as_str())
        .field("bytes", download.bytes.map(|bytes| bytes as f64))
        .field("startedAt", milliseconds(download.started_at))
}
