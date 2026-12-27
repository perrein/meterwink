//! What a page needs to open, for the time when a reading keeps the device busy.

use std::sync::{Arc, Mutex, PoisonError};

use crate::board::memory::outside;

/// Shared with the web server, which gives these answers itself while there are any.
#[derive(Clone, Default)]
pub struct Shown(Arc<Mutex<Vec<Page>>>);

/// A path of the API, and its answer.
type Page = (&'static str, Arc<Answer>);

pub struct Answer {
    pub content_type: &'static str,
    pub body: Vec<u8>,
}

impl Shown {
    /// The answer to a `GET` of this path during a reading, or `None` when the device has the time to answer.
    pub fn get(&self, path: &str) -> Option<Arc<Answer>> {
        let pages = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        pages.iter().find(|(known, _)| *known == path).map(|(_, answer)| answer.clone())
    }

    pub(crate) fn set(&self, path: &'static str, content_type: &'static str, body: &[u8]) {
        let page = (path, Arc::new(Answer { content_type, body: outside(body) }));
        self.0.lock().unwrap_or_else(PoisonError::into_inner).push(page);
    }

    pub(crate) fn clear(&self) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).clear();
    }
}
