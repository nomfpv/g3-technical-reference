//! The launch seam — deliberately out of scope for this crate.
//!
//! The eight transport verbs in [`crate::primitives`] stage bytes and read
//! status; none of them executes anything. Turning a staged, committed file
//! into a running process is a separate step the vendor calls
//! `stock.bootstrap.launch`, and it only has meaning on a device where uid 0 is
//! already available (the community obtains that separately — see
//! `grom-labs/toolya`, `fpv-wtf/wtfos`). This crate therefore models launch as
//! a **trait with no real implementation here**, mirroring
//! [`g3_usb::transport::UsbBus`]/`Unavailable`: the pipeline can be built and
//! tested against a fake, and a real backend drops in later without touching any
//! call site.
//!
//! [`UnavailableLaunch`] is the honest default: it returns
//! [`LaunchError::Unsupported`] for every call and never reports a phantom
//! success. Nothing in this module writes a path, escalates a privilege or
//! encodes an execution trigger; those are the caller's to provide against a
//! device they own and have already rooted.

use std::fmt;
use std::path::{Path, PathBuf};

/// A handle to a launch the backend started. Opaque to this crate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchTicket {
    /// Remote path the payload was written to, for correlation only.
    remote_path: PathBuf,
    /// Backend-defined identifier (a pid, a job id, a marker filename).
    token: String,
}

impl LaunchTicket {
    /// Build a ticket. Only a backend constructs these.
    pub fn new(remote_path: impl Into<PathBuf>, token: impl Into<String>) -> Self {
        Self {
            remote_path: remote_path.into(),
            token: token.into(),
        }
    }

    /// Remote path the payload was written to.
    pub fn remote_path(&self) -> &Path {
        &self.remote_path
    }

    /// Backend-defined identifier for the started process.
    pub fn token(&self) -> &str {
        &self.token
    }
}

/// What the payload reported after it was started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// The payload has not yet written its status file.
    Pending,
    /// The payload reported success, with whatever bytes it wrote.
    Done(Vec<u8>),
    /// The payload reported a failure code.
    Failed(i32),
}

/// Why a launch could not be started or observed.
///
/// These are the states a real backend must distinguish; they are not produced
/// by any code in this crate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LaunchError {
    /// No launch backend is compiled into this build.
    Unsupported {
        /// What is missing.
        what: &'static str,
    },
    /// The context is not uid 0, so nothing may be executed.
    NotRoot,
    /// The remote path is not writable in the current context.
    PathNotWritable {
        /// The path that was refused.
        path: PathBuf,
    },
    /// The payload was written but refused execution.
    ExecDenied,
    /// The launch did not start, or its status did not arrive, in time.
    LaunchTimeout {
        /// Milliseconds waited.
        waited_ms: u32,
    },
}

impl fmt::Display for LaunchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported { what } => write!(f, "unsupported: {what}"),
            Self::NotRoot => write!(f, "launch context is not uid 0"),
            Self::PathNotWritable { path } => {
                write!(f, "remote path is not writable: {}", path.display())
            }
            Self::ExecDenied => write!(f, "payload was written but execution was denied"),
            Self::LaunchTimeout { waited_ms } => {
                write!(f, "launch did not start within {waited_ms} ms")
            }
        }
    }
}

impl std::error::Error for LaunchError {}

/// Start a staged payload and read back what it reports.
///
/// Implementations live outside this crate. The trait exists so the staging and
/// read pipeline can be driven end to end against a fake, and so a real backend
/// — against a device the caller owns and has already rooted — can be supplied
/// without changing any caller.
pub trait LaunchBackend {
    /// Write `payload` to `remote_path` and execute it with stdout/stderr
    /// detached. Returns once the process is *started*, not once it finishes.
    fn install_and_launch(
        &mut self,
        payload: &[u8],
        remote_path: &Path,
    ) -> Result<LaunchTicket, LaunchError>;

    /// Read back the status the payload writes for a started launch.
    fn poll_status(&mut self, ticket: &LaunchTicket) -> Result<Status, LaunchError>;
}

/// The backend this build ships: none.
///
/// // FILL: a real backend belongs in a separate, caller-owned crate, against a
/// // device that is already rooted. It is intentionally absent here so this
/// // crate stays an uploader.
#[derive(Debug, Default, Clone, Copy)]
pub struct UnavailableLaunch;

const NO_LAUNCH: &str =
    "launch backend: this build stages and reads only; it executes nothing on the device";

impl LaunchBackend for UnavailableLaunch {
    fn install_and_launch(
        &mut self,
        _payload: &[u8],
        _remote_path: &Path,
    ) -> Result<LaunchTicket, LaunchError> {
        Err(LaunchError::Unsupported { what: NO_LAUNCH })
    }

    fn poll_status(&mut self, _ticket: &LaunchTicket) -> Result<Status, LaunchError> {
        Err(LaunchError::Unsupported { what: NO_LAUNCH })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_backend_executes_nothing() {
        let mut backend = UnavailableLaunch;
        assert!(matches!(
            backend.install_and_launch(b"payload", Path::new("/blackbox/upgrade/x")),
            Err(LaunchError::Unsupported { .. })
        ));
        let ticket = LaunchTicket::new("/blackbox/upgrade/x", "job-1");
        assert!(matches!(
            backend.poll_status(&ticket),
            Err(LaunchError::Unsupported { .. })
        ));
    }

    /// A fake backend used to drive the pipeline in tests. It records the push
    /// and hands back a canned status; it never touches a device. This is the
    /// shape a real backend takes, but it executes nothing.
    #[derive(Debug, Default)]
    struct FakeLaunch {
        pushed: Vec<(PathBuf, usize)>,
        status: Option<Status>,
    }

    impl LaunchBackend for FakeLaunch {
        fn install_and_launch(
            &mut self,
            payload: &[u8],
            remote_path: &Path,
        ) -> Result<LaunchTicket, LaunchError> {
            self.pushed.push((remote_path.to_path_buf(), payload.len()));
            Ok(LaunchTicket::new(remote_path, "fake-1"))
        }

        fn poll_status(&mut self, _ticket: &LaunchTicket) -> Result<Status, LaunchError> {
            Ok(self.status.clone().unwrap_or(Status::Pending))
        }
    }

    #[test]
    fn a_fake_backend_lets_the_pipeline_run_without_a_device() {
        let mut backend = FakeLaunch {
            status: Some(Status::Done(b"ok".to_vec())),
            ..FakeLaunch::default()
        };
        let ticket = backend
            .install_and_launch(b"capsule-bytes", Path::new("/blackbox/upgrade/g3-upload-core"))
            .expect("fake accepts the push");
        assert_eq!(ticket.token(), "fake-1");
        assert_eq!(backend.pushed, vec![(PathBuf::from("/blackbox/upgrade/g3-upload-core"), 13)]);
        assert_eq!(backend.poll_status(&ticket), Ok(Status::Done(b"ok".to_vec())));
    }
}
