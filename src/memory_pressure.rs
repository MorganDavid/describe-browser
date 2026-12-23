//! Hears from macOS how short memory is, and passes it on. Knows nothing of tabs.

use crate::deciding_which_tabs_to_unload::HowShortMemoryIs;
use block2::RcBlock;
use dispatch2::{
    _dispatch_source_type_memorypressure, DispatchObject as _, DispatchQueue, DispatchRetained,
    DispatchSource, dispatch_source_memorypressure_flags_t, dispatch_source_type_t,
};
use futures::channel::mpsc::UnboundedSender;
use std::ptr::NonNull;

/// Listens for as long as it lives.
pub struct MemoryPressure {
    source: DispatchRetained<DispatchSource>,
}

impl MemoryPressure {
    /// Sends each new level, on the main thread. Nothing is sent at the start, so memory
    /// counts as not short until macOS says otherwise.
    pub fn listen(levels: UnboundedSender<HowShortMemoryIs>) -> Self {
        let mask = dispatch_source_memorypressure_flags_t::DISPATCH_MEMORYPRESSURE_NORMAL.0
            | dispatch_source_memorypressure_flags_t::DISPATCH_MEMORYPRESSURE_WARN.0
            | dispatch_source_memorypressure_flags_t::DISPATCH_MEMORYPRESSURE_CRITICAL.0;
        // SAFETY: This is the type that macOS defines for memory pressure, and the mask
        // has only its flags.
        let source = unsafe {
            let kind = &raw const _dispatch_source_type_memorypressure as dispatch_source_type_t;
            DispatchSource::new(kind, 0, mask as usize, Some(DispatchQueue::main()))
        };
        // The source owns the handler, so the handler mustn't own the source. `Drop` cancels
        // it before it goes, and then the handler never runs again.
        let heard_from = NonNull::from(&*source);
        let handler = RcBlock::new(move || {
            // SAFETY: See above.
            let data = unsafe { heard_from.as_ref() }.data() as u64;
            let level = understand_level(data);
            // Fails only while the browser quits.
            levels.unbounded_send(level).ok();
        });
        // SAFETY: Dispatch copies the block.
        unsafe { source.set_event_handler_with_block(RcBlock::as_ptr(&handler)) };
        source.resume();
        Self { source }
    }
}

impl Drop for MemoryPressure {
    fn drop(&mut self) {
        self.source.cancel();
    }
}

/// The worst of the flags that are set.
fn understand_level(flags: u64) -> HowShortMemoryIs {
    let flag = |flag: dispatch_source_memorypressure_flags_t| flags & flag.0 as u64 != 0;
    if flag(dispatch_source_memorypressure_flags_t::DISPATCH_MEMORYPRESSURE_CRITICAL) {
        HowShortMemoryIs::VeryShort
    } else if flag(dispatch_source_memorypressure_flags_t::DISPATCH_MEMORYPRESSURE_WARN) {
        HowShortMemoryIs::Short
    } else {
        HowShortMemoryIs::NotShort
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_worst_flag_counts() {
        assert_eq!(understand_level(0x1), HowShortMemoryIs::NotShort);
        assert_eq!(understand_level(0x2), HowShortMemoryIs::Short);
        assert_eq!(understand_level(0x4), HowShortMemoryIs::VeryShort);
        assert_eq!(understand_level(0x6), HowShortMemoryIs::VeryShort);
    }
}
