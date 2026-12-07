//! Windows job object with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` (BRIEF §10.4),
//! so the backend dies with the UI, including on a crash.
//!
//! The only module allowed `unsafe`: it calls the Win32 APIs CreateJobObjectW,
//! SetInformationJobObject, AssignProcessToJobObject, TerminateJobObject and
//! CloseHandle. No other code in the crate uses unsafe.
#![allow(unsafe_code)]

#[cfg(windows)]
mod imp {
    use std::os::windows::io::AsRawHandle;
    use std::process::Child;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, TerminateJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };

    pub struct Job(HANDLE);

    // The handle is an opaque kernel object reference, valid on any thread.
    unsafe impl Send for Job {}

    impl Job {
        /// Create a kill-on-close job and put `child` in it.
        pub fn adopt(child: &Child) -> Result<Job, String> {
            // SAFETY: null attributes and null name are documented as valid.
            let h = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
            if h.is_null() {
                return Err(format!(
                    "CreateJobObjectW failed: {}",
                    std::io::Error::last_os_error()
                ));
            }
            let job = Job(h);
            // SAFETY: zeroed is a valid bit pattern for this plain C struct.
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            // SAFETY: pointer and size describe `info`, which outlives the call.
            let ok = unsafe {
                SetInformationJobObject(
                    job.0,
                    JobObjectExtendedLimitInformation,
                    &info as *const _ as *const core::ffi::c_void,
                    std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                )
            };
            if ok == 0 {
                return Err(format!(
                    "SetInformationJobObject failed: {}",
                    std::io::Error::last_os_error()
                ));
            }
            // SAFETY: the child's process handle is valid while `child` lives.
            let ok = unsafe { AssignProcessToJobObject(job.0, child.as_raw_handle() as HANDLE) };
            if ok == 0 {
                return Err(format!(
                    "AssignProcessToJobObject failed: {}",
                    std::io::Error::last_os_error()
                ));
            }
            Ok(job)
        }

        pub fn terminate(&self) {
            // SAFETY: self.0 is a live job handle.
            unsafe { TerminateJobObject(self.0, 1) };
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            // SAFETY: closed exactly once. Closing the last handle kills the job.
            unsafe { CloseHandle(self.0) };
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub struct Job;
    impl Job {
        pub fn adopt(_: &std::process::Child) -> Result<Job, String> {
            Ok(Job)
        }
        pub fn terminate(&self) {}
    }
}

pub use imp::Job;
