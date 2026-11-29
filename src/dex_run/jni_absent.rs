use std::sync::Arc;

use super::*;

impl DexProgram {
    pub(in crate::dex_run) fn set_attached_thread_waker(
        &self,
        _waker: Arc<dyn Fn() + Send + Sync>,
    ) {
    }

    pub(in crate::dex_run) fn serve_attachment_requests(&self) -> usize {
        0
    }

    pub(in crate::dex_run) fn serve_attached_threads(
        &self,
        _depth: usize,
        _stop: &dyn Fn() -> bool,
    ) -> usize {
        0
    }

    pub(in crate::dex_run) fn wait_for_attached_thread(&self, _depth: usize) -> usize {
        0
    }

    pub(in crate::dex_run) fn is_attached_peer(&self, _thread: &str) -> bool {
        false
    }
}
