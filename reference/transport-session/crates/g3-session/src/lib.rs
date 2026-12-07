//! Verify capabilities independently of an enable backend's return value.
//!
//! The transport must use a pinned, direct USB connection. No implementation
//! is supplied here; tests exercise verification against a deterministic fake.
//! A session owns that transport, is not serializable or cloneable, and is
//! invalidated by a reconnect, reboot, context change or failed revalidation.
#![forbid(unsafe_code)]

use std::fmt;

const TIMEOUT_MS: u32 = 3_000;
const MAX_REPLY: usize = 4_096;

/// Physical USB identity. USB serial and Android properties are distinct.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetPin {
    pub physical_path: String,
    pub usb_serial: String,
}

/// Generation must change whenever the native connection is reopened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandChannel {
    DirectUsbAdb,
}

/// A binding describes the actual opened channel, not the enable backend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binding {
    pub target: TargetPin,
    pub generation: u64,
    pub channel: CommandChannel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpectedDevice {
    pub product: String,
    pub firmware: String,
}

/// Caller supplies fresh randomness from the platform CSPRNG for every probe.
/// A challenge correlates replies; it does not authenticate a hostile device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Challenge([u8; 32]);

impl Challenge {
    pub fn new(random: [u8; 32]) -> Self {
        Self(random)
    }

    pub fn hex(&self) -> String {
        self.0.iter().map(|b| format!("{b:02x}")).collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    Unsupported,
    Transport(String),
    InvalidIdentity,
    TargetChanged,
    ConnectionChanged,
    CommandFailed,
    InvalidReply,
    OutputTooLarge,
    NotRoot(u32),
    DeviceMismatch,
    ContextChanged,
    ExecutionNotVerified,
    StaleSession,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "session verification: {self:?}")
    }
}

impl std::error::Error for Error {}

#[derive(Debug)]
pub struct Reply {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    /// Unknown exit status is not success.
    pub exit_code: Option<i32>,
}

/// A native helper must write exactly this nonce, its euid and SELinux domain.
/// The transport stages a reviewed target-native executable into a NEW private
/// scratch directory, verifies its digest, invokes the executable directly
/// (not `sh script`), and removes only its owned scratch files afterwards.
#[derive(Debug)]
pub struct NativeProbeRequest {
    pub directory: String,
    pub nonce: String,
    pub timeout_ms: u32,
    pub max_reply: usize,
}

#[derive(Debug)]
pub struct NativeProbeReply {
    pub reply: Reply,
    pub digest_verified: bool,
    pub cleanup_succeeded: bool,
}

/// Implement in a native USB/ADB adapter, independently of Toolya's enable log.
/// Each call must honor the deadline and output ceiling during I/O, not merely
/// truncate data afterwards. Re-enumeration must never select the first device.
pub trait SessionTransport {
    fn binding(&self) -> Result<Binding, Error>;
    fn run(&mut self, command: &str, timeout_ms: u32, max_reply: usize) -> Result<Reply, Error>;
    fn native_probe(&mut self, _request: &NativeProbeRequest) -> Result<NativeProbeReply, Error> {
        Err(Error::Unsupported)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Enforcement {
    Enforcing,
    Permissive,
    Disabled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Observations {
    pub euid: u32,
    pub selinux_domain: String,
    pub enforcement: Enforcement,
    pub product: String,
    pub firmware: String,
    pub boot_id: String,
}

/// Reconnect behavior starts unknown. A successful reopen never revives this
/// session; construct and verify a NEW session against the retained TargetPin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReconnectionBehavior {
    NotTested,
}

#[derive(Debug)]
pub struct CapabilitySession<T: SessionTransport> {
    transport: T,
    binding: Binding,
    observed: Observations,
    writable_exec: Option<String>,
    stale: bool,
}

impl<T: SessionTransport> CapabilitySession<T> {
    pub fn verify(
        mut transport: T,
        target: &TargetPin,
        expected: &ExpectedDevice,
        challenge: &Challenge,
    ) -> Result<Self, Error> {
        if target.physical_path.is_empty()
            || target.usb_serial.is_empty()
            || expected.product.is_empty()
            || expected.firmware.is_empty()
        {
            return Err(Error::InvalidIdentity);
        }
        let binding = transport.binding()?;
        if &binding.target != target {
            return Err(Error::TargetChanged);
        }
        let observed = observe(&mut transport, challenge)?;
        if observed.product != expected.product || observed.firmware != expected.firmware {
            return Err(Error::DeviceMismatch);
        }
        check_binding(&transport, &binding)?;
        Ok(Self {
            transport,
            binding,
            observed,
            writable_exec: None,
            stale: false,
        })
    }

    /// Historical observations, not a transferable authorization token.
    pub fn observations(&self) -> &Observations {
        &self.observed
    }

    pub fn command_channel(&self) -> CommandChannel {
        self.binding.channel
    }

    pub fn reconnection_behavior(&self) -> ReconnectionBehavior {
        ReconnectionBehavior::NotTested
    }

    /// Every future operation must revalidate before using a cached capability.
    /// A failed check irreversibly invalidates this session and its exec proof.
    pub fn revalidate(&mut self, challenge: &Challenge) -> Result<(), Error> {
        if self.stale {
            return Err(Error::StaleSession);
        }
        let result = (|| {
            check_binding(&self.transport, &self.binding)?;
            let observed = observe(&mut self.transport, challenge)?;
            check_binding(&self.transport, &self.binding)?;
            if observed != self.observed {
                return Err(Error::ContextChanged);
            }
            Ok(())
        })();
        if result.is_err() {
            self.invalidate();
        }
        result
    }

    /// An actual write/hash/native-exec/cleanup probe is required. Root, mount
    /// flags, chmod, `test -x` or a successfully interpreted script do not suffice.
    pub fn verify_writable_exec(&mut self, challenge: &Challenge) -> Result<&str, Error> {
        self.revalidate(challenge)?;
        let nonce = challenge.hex();
        let directory = format!("/data/local/tmp/g3-probe-{nonce}");
        let request = NativeProbeRequest {
            directory,
            nonce,
            timeout_ms: TIMEOUT_MS,
            max_reply: MAX_REPLY,
        };
        let result = (|| {
            let proof = self.transport.native_probe(&request)?;
            let output = checked_text(proof.reply)?;
            let expected = format!(
                "g3_EXEC_V1|{}|{}|{}",
                request.nonce, self.observed.euid, self.observed.selinux_domain
            );
            if !proof.digest_verified || !proof.cleanup_succeeded || output != expected {
                return Err(Error::ExecutionNotVerified);
            }
            self.revalidate(challenge)?;
            Ok(())
        })();
        if let Err(error) = result {
            // A denied capability does not mean the read-only shell is unusable.
            self.writable_exec = None;
            return Err(error);
        }
        self.writable_exec = Some("/data/local/tmp".to_owned());
        Ok(self.writable_exec.as_deref().expect("assigned above"))
    }

    /// Explicit transport-disconnect notification from the native event loop.
    pub fn invalidate(&mut self) {
        self.stale = true;
        self.writable_exec = None;
    }
}

fn check_binding<T: SessionTransport>(transport: &T, expected: &Binding) -> Result<(), Error> {
    let actual = transport.binding()?;
    if actual.target != expected.target {
        return Err(Error::TargetChanged);
    }
    if actual.generation != expected.generation {
        return Err(Error::ConnectionChanged);
    }
    Ok(())
}

fn text<T: SessionTransport>(transport: &mut T, command: &str) -> Result<String, Error> {
    checked_text(transport.run(command, TIMEOUT_MS, MAX_REPLY)?)
}

fn checked_text(reply: Reply) -> Result<String, Error> {
    if reply.stdout.len().saturating_add(reply.stderr.len()) > MAX_REPLY {
        return Err(Error::OutputTooLarge);
    }
    if reply.exit_code != Some(0) {
        return Err(Error::CommandFailed);
    }
    let value = String::from_utf8(reply.stdout).map_err(|_| Error::InvalidReply)?;
    let value = value.trim_end_matches(['\r', '\n']);
    if value.is_empty() || value.chars().any(|c| c.is_control()) {
        return Err(Error::InvalidReply);
    }
    Ok(value.to_owned())
}

fn observe<T: SessionTransport>(
    transport: &mut T,
    challenge: &Challenge,
) -> Result<Observations, Error> {
    let nonce = challenge.hex();
    if text(transport, &format!("printf '%s' '{nonce}'"))? != nonce {
        return Err(Error::InvalidReply);
    }
    // Capture boot/context both before and after the other reads. A disconnect
    // or transition during verification cannot produce a mixed observation.
    let boot_id = text(transport, "cat /proc/sys/kernel/random/boot_id")?;
    if boot_id.len() != 36
        || !boot_id.bytes().enumerate().all(|(i, b)| {
            if [8, 13, 18, 23].contains(&i) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
    {
        return Err(Error::InvalidReply);
    }
    let domain = text(transport, "cat /proc/self/attr/current")?;
    if domain.split(':').count() < 4 || domain.bytes().any(|b| b.is_ascii_whitespace()) {
        return Err(Error::InvalidReply);
    }
    let euid = text(transport, "id -u")?
        .parse()
        .map_err(|_| Error::InvalidReply)?;
    if euid != 0 {
        return Err(Error::NotRoot(euid));
    }
    let enforcement = match text(transport, "getenforce")?.as_str() {
        "Enforcing" => Enforcement::Enforcing,
        "Permissive" => Enforcement::Permissive,
        "Disabled" => Enforcement::Disabled,
        _ => return Err(Error::InvalidReply),
    };
    let product = text(transport, "getprop ro.product.device")?;
    let firmware = text(transport, "getprop ro.build.version.incremental")?;
    if text(transport, "cat /proc/sys/kernel/random/boot_id")? != boot_id
        || text(transport, "cat /proc/self/attr/current")? != domain
    {
        return Err(Error::ContextChanged);
    }
    Ok(Observations {
        euid,
        selinux_domain: domain,
        enforcement,
        product,
        firmware,
        boot_id,
    })
}

#[cfg(test)]
mod tests;
