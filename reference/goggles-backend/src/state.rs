//! What the backend knows about the device between calls: the last `Status` an observation
//! returned, plus the single-operation slot that keeps two mutating commands off the wire.
//!
//! The cached status is only as good as the observation that wrote it — mutating commands
//! re-observe through `dispatch::gate` instead of trusting it, and anything that invalidates
//! the device stores `Status::unknown()` rather than predicting what comes back.

use crate::{error::WireError, protocol::Status};
use std::sync::{Arc, Mutex};

pub struct State {
    pub status: Mutex<Status>,
    operation: Arc<Mutex<Option<&'static str>>>,
}
impl Default for State {
    fn default() -> Self {
        Self {
            status: Mutex::new(Status::unknown()),
            operation: Arc::new(Mutex::new(None)),
        }
    }
}
pub struct Operation {
    operation: Arc<Mutex<Option<&'static str>>>,
}
impl State {
    pub fn reserve(&self, name: &'static str) -> Result<Operation, WireError> {
        let mut operation = self.operation.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(blocking) = *operation {
            return Err(WireError::internal(format!(
                "blocking operation: {blocking}"
            )));
        }
        *operation = Some(name);
        Ok(Operation {
            operation: self.operation.clone(),
        })
    }
    pub fn observed(&self) -> Status {
        self.status
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }
    pub fn update(&self, status: Status) {
        *self.status.lock().unwrap_or_else(|p| p.into_inner()) = status;
    }
}
impl Drop for Operation {
    fn drop(&mut self) {
        *self.operation.lock().unwrap_or_else(|p| p.into_inner()) = None;
    }
}
