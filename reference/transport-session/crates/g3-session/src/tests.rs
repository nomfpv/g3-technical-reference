use super::*;

#[derive(Debug)]
struct FakeTransport {
    binding: Binding,
    euid: u32,
    domain: String,
    boot: String,
    firmware: String,
    exit_code: Option<i32>,
    oversized: bool,
    stale_nonce: bool,
    allow_exec: bool,
    cleanup: bool,
    rebind_during_probe: bool,
    boot_reads: usize,
    reboot_during_observation: bool,
}

fn pin() -> TargetPin {
    TargetPin {
        physical_path: "usb-port-1".into(),
        usb_serial: "USB123".into(),
    }
}

fn expected() -> ExpectedDevice {
    ExpectedDevice {
        product: "e3t_zv902".into(),
        firmware: "38460".into(),
    }
}

fn challenge() -> Challenge {
    Challenge::new([0xab; 32])
}

impl Default for FakeTransport {
    fn default() -> Self {
        Self {
            binding: Binding {
                target: pin(),
                generation: 1,
                channel: CommandChannel::DirectUsbAdb,
            },
            euid: 0,
            domain: "u:r:adbd:s0".into(),
            boot: "12345678-1234-1234-1234-123456789abc".into(),
            firmware: "38460".into(),
            exit_code: Some(0),
            oversized: false,
            stale_nonce: false,
            allow_exec: false,
            cleanup: true,
            rebind_during_probe: false,
            boot_reads: 0,
            reboot_during_observation: false,
        }
    }
}

impl SessionTransport for FakeTransport {
    fn binding(&self) -> Result<Binding, Error> {
        Ok(self.binding.clone())
    }

    fn run(&mut self, command: &str, timeout: u32, max_reply: usize) -> Result<Reply, Error> {
        assert_eq!(timeout, TIMEOUT_MS);
        assert_eq!(max_reply, MAX_REPLY);
        let output = if command.starts_with("printf '%s' '") {
            if self.stale_nonce {
                "stale".into()
            } else {
                command
                    .strip_prefix("printf '%s' '")
                    .unwrap()
                    .trim_end_matches('\'')
                    .into()
            }
        } else {
            match command {
                "id -u" => self.euid.to_string(),
                "getenforce" => "Enforcing".into(),
                "cat /proc/self/attr/current" => self.domain.clone(),
                "getprop ro.product.device" => "e3t_zv902".into(),
                "getprop ro.build.version.incremental" => self.firmware.clone(),
                "cat /proc/sys/kernel/random/boot_id" => {
                    self.boot_reads += 1;
                    if self.reboot_during_observation && self.boot_reads == 2 {
                        "aaaaaaaa-1234-1234-1234-123456789abc".into()
                    } else {
                        self.boot.clone()
                    }
                }
                other => panic!("unexpected probe command: {other}"),
            }
        };
        Ok(Reply {
            stdout: if self.oversized {
                vec![b'x'; MAX_REPLY + 1]
            } else {
                output.into_bytes()
            },
            stderr: Vec::new(),
            exit_code: self.exit_code,
        })
    }

    fn native_probe(&mut self, request: &NativeProbeRequest) -> Result<NativeProbeReply, Error> {
        assert!(request
            .directory
            .starts_with("/data/local/tmp/g3-probe-"));
        if !self.allow_exec {
            return Err(Error::ExecutionNotVerified);
        }
        if self.rebind_during_probe {
            self.binding.generation += 1;
        }
        Ok(NativeProbeReply {
            reply: Reply {
                stdout: format!(
                    "g3_EXEC_V1|{}|{}|{}",
                    request.nonce, self.euid, self.domain
                )
                .into_bytes(),
                stderr: vec![],
                exit_code: Some(0),
            },
            digest_verified: true,
            cleanup_succeeded: self.cleanup,
        })
    }
}

fn session() -> CapabilitySession<FakeTransport> {
    CapabilitySession::verify(FakeTransport::default(), &pin(), &expected(), &challenge()).unwrap()
}

#[test]
fn enforcing_root_has_no_implicit_execution_capability() {
    let mut session = session();
    assert_eq!(session.observations().euid, 0);
    assert_eq!(session.observations().enforcement, Enforcement::Enforcing);
    assert!(session.writable_exec.is_none());
    assert_eq!(
        session.verify_writable_exec(&challenge()),
        Err(Error::ExecutionNotVerified)
    );
    assert!(session.revalidate(&challenge()).is_ok());
}

#[test]
fn wrong_device_or_firmware_is_rejected() {
    let mut fake = FakeTransport::default();
    fake.binding.target.usb_serial = "OTHER".into();
    assert_eq!(
        CapabilitySession::verify(fake, &pin(), &expected(), &challenge()).unwrap_err(),
        Error::TargetChanged
    );
    let fake = FakeTransport {
        firmware: "other".into(),
        ..FakeTransport::default()
    };
    assert_eq!(
        CapabilitySession::verify(fake, &pin(), &expected(), &challenge()).unwrap_err(),
        Error::DeviceMismatch
    );
}

#[test]
fn shell_uid_is_not_accepted_as_root() {
    let fake = FakeTransport {
        euid: 2000,
        ..FakeTransport::default()
    };
    assert_eq!(
        CapabilitySession::verify(fake, &pin(), &expected(), &challenge()).unwrap_err(),
        Error::NotRoot(2000)
    );
}

#[test]
fn enable_success_cannot_substitute_for_fresh_command_reply() {
    let fake = FakeTransport {
        stale_nonce: true,
        ..FakeTransport::default()
    };
    assert_eq!(
        CapabilitySession::verify(fake, &pin(), &expected(), &challenge()).unwrap_err(),
        Error::InvalidReply
    );
}

#[test]
fn failed_or_unknown_command_status_is_not_success() {
    for exit_code in [None, Some(1)] {
        let fake = FakeTransport {
            exit_code,
            ..FakeTransport::default()
        };
        assert_eq!(
            CapabilitySession::verify(fake, &pin(), &expected(), &challenge()).unwrap_err(),
            Error::CommandFailed
        );
    }
}

#[test]
fn excessive_output_is_rejected() {
    let fake = FakeTransport {
        oversized: true,
        ..FakeTransport::default()
    };
    assert_eq!(
        CapabilitySession::verify(fake, &pin(), &expected(), &challenge()).unwrap_err(),
        Error::OutputTooLarge
    );
}

#[test]
fn reboot_during_observation_is_rejected() {
    let fake = FakeTransport {
        reboot_during_observation: true,
        ..FakeTransport::default()
    };
    assert_eq!(
        CapabilitySession::verify(fake, &pin(), &expected(), &challenge()).unwrap_err(),
        Error::ContextChanged
    );
}

#[test]
fn reconnect_permanently_invalidates_previous_capabilities() {
    let mut session = session();
    session.transport.binding.generation += 1;
    assert_eq!(
        session.revalidate(&challenge()),
        Err(Error::ConnectionChanged)
    );
    session.transport.binding.generation -= 1;
    assert_eq!(session.revalidate(&challenge()), Err(Error::StaleSession));
}

#[test]
fn domain_and_boot_changes_invalidate_session() {
    let mut changed_domain = session();
    changed_domain.transport.domain = "u:r:other:s0".into();
    assert_eq!(
        changed_domain.revalidate(&challenge()),
        Err(Error::ContextChanged)
    );
    let mut changed_boot = session();
    changed_boot.transport.boot = "aaaaaaaa-1234-1234-1234-123456789abc".into();
    assert_eq!(
        changed_boot.revalidate(&challenge()),
        Err(Error::ContextChanged)
    );
}

#[test]
fn native_execution_requires_cleanup_and_post_probe_binding() {
    let mut session = session();
    session.transport.allow_exec = true;
    session.transport.cleanup = false;
    assert_eq!(
        session.verify_writable_exec(&challenge()),
        Err(Error::ExecutionNotVerified)
    );
    session.transport.cleanup = true;
    session.transport.rebind_during_probe = true;
    assert_eq!(
        session.verify_writable_exec(&challenge()),
        Err(Error::ConnectionChanged)
    );
    assert!(session.writable_exec.is_none());
}

#[test]
fn successful_native_probe_grants_only_its_observed_directory() {
    let mut session = session();
    session.transport.allow_exec = true;
    assert_eq!(
        session.verify_writable_exec(&challenge()).unwrap(),
        "/data/local/tmp"
    );
    assert_eq!(
        session.reconnection_behavior(),
        ReconnectionBehavior::NotTested
    );
    session.invalidate();
    assert!(session.writable_exec.is_none());
}
