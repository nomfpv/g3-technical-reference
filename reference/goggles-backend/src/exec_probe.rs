//! Device execution probe: the one command that proves the headset will execute a
//! script we wrote into `/data/local/tmp`, plus the two invariants that are easy to
//! lose at the call site.
//!
//! *Every path that creates the script tries to remove it.* The emitted script removes
//! the file in band (an explicit `rm -f` before it reports any verdict, plus
//! `trap ... EXIT HUP INT TERM`), and `Guard` re-issues `rm -f` through `Drop` for every
//! path where the device did not confirm that happened: a write that fails halfway, an
//! unreadable reply, a panic, or any early return out of `probe`.
//!
//! The residue the host cannot cover is a transport that stops answering altogether — a
//! timeout, a pulled cable, a killed backend. The removal command then fails too, and a
//! ~30-byte script stays in `/data/local/tmp` under a name (`PREFIX` + `package::unique`)
//! that no later attempt reuses or truncates, so it can never be mistaken for a live
//! probe. Nothing sweeps those names yet; a sweep costs a device round trip and belongs
//! to whoever owns the caller.
//!
//! *"The device refused" is not "we could not ask".* The previous probe reported a failed
//! creation as the number `125`, and the caller folded that — and every other number —
//! into `false`, so "we could not ask" arrived as "the device said no". The replies are
//! symbolic now (`RAN=<status>` or `NO_SCRIPT`), and anything we cannot read is
//! `Outcome::Unavailable`, which reaches the wire as `null` and is never evidence that
//! the device cannot execute.
use crate::package;

/// Probe scripts live in the world-writable `/data/local/tmp`, which survives a
/// reboot, so each attempt gets a name it can remove on its own.
pub const PREFIX: &str = "/data/local/tmp/gogglesctl-exec-";

/// What one probe attempt established.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// The device wrote and ran the script; the interpreter exited 0.
    Executed,
    /// The device wrote and ran the script; the interpreter exited non-zero.
    Refused,
    /// Nothing ran, or we never learned what did: no script, no transport, no
    /// recognised reply. Never evidence that the device cannot execute.
    Unavailable,
}

impl Outcome {
    /// `session.exec_probe` on the wire, which stays three-valued: only `Some(_)` is
    /// an answer the device actually gave.
    pub fn wire(self) -> Option<bool> {
        match self {
            Outcome::Executed => Some(true),
            Outcome::Refused => Some(false),
            Outcome::Unavailable => None,
        }
    }
}

/// One command on the device. The caller owns transport, deadlines and the
/// structured exit marker; this module owns the script and its removal.
pub trait Shell {
    fn run(&mut self, script: &str) -> Result<String, String>;
}

/// Unique script path for one attempt.
pub fn path() -> String {
    format!("{PREFIX}{}", package::unique())
}

/// Unconditional removal of one probe script. The path is generated here and never
/// comes from a request, so it needs no quoting and cannot name another file.
pub fn removal(path: &str) -> String {
    format!("rm -f {path}")
}

/// The probe script. Noclobber keeps an unrelated file from being truncated. The explicit
/// `rm -f` runs *before* the verdict is printed, so a reply on its own proves the in-band
/// removal already ran; the trap repeats it for the exits that never reach the rest of the
/// body (the write-failure branch, `SIGHUP`, `SIGINT`, `SIGTERM`). Neither covers a
/// SIGKILLed shell — `Guard` covers that from the host while the transport still answers.
/// The replies are symbolic, so a bare number can only come from the interpreter itself.
pub fn script(path: &str) -> String {
    format!(
        "umask 077; p={path}; trap 'rm -f \"$p\"' EXIT HUP INT TERM; \
         if (set -C; printf '#!/system/bin/sh\\nexit 0\\n' > \"$p\"); then \
             chmod 700 \"$p\" && \"$p\"; r=$?; rm -f \"$p\"; printf 'RAN=%s' \"$r\"; \
         else printf 'NO_SCRIPT'; fi"
    )
}

/// Reads the script's reply. `NO_SCRIPT` (creation or write refused, possibly leaving
/// a partial file), an empty body, the retired magic `125` and anything else we do not
/// recognise are all `Unavailable`: a probe we could not read is not a refusal.
pub fn interpret(reply: &str) -> Outcome {
    let Some(status) = reply.trim().strip_prefix("RAN=") else {
        return Outcome::Unavailable;
    };
    if status.is_empty() || !status.bytes().all(|byte| byte.is_ascii_digit()) {
        return Outcome::Unavailable;
    }
    match status.parse::<u32>() {
        Ok(0) => Outcome::Executed,
        Ok(_) => Outcome::Refused,
        Err(_) => Outcome::Unavailable,
    }
}

/// Removes the probe script when it goes out of scope unless the device confirmed the
/// script already removed itself. It holds the shell borrow, so the probe body has to
/// run through it and an early return cannot bypass the cleanup.
pub struct Guard<'a, S: Shell> {
    shell: &'a mut S,
    path: String,
    armed: bool,
}

impl<'a, S: Shell> Guard<'a, S> {
    pub fn new(shell: &'a mut S, path: String) -> Self {
        Self {
            shell,
            path,
            armed: true,
        }
    }

    pub fn run(&mut self, script: &str) -> Result<String, String> {
        self.shell.run(script)
    }

    /// Only called once the device confirmed the script ran to completion.
    fn confirm_removed(&mut self) {
        self.armed = false;
    }
}

impl<S: Shell> Drop for Guard<'_, S> {
    fn drop(&mut self) {
        if self.armed {
            // Best effort: `Drop` cannot report, and the path belongs to this attempt
            // alone, so the removal can never reach another probe's script.
            let _ = self.shell.run(&removal(&self.path));
        }
    }
}

/// Writes, runs and tries to remove the probe script on every path, including the ones
/// that never produced a verdict (see the module note on the dead-transport residue).
pub fn probe<S: Shell>(shell: &mut S, path: &str) -> Outcome {
    let mut guard = Guard::new(shell, path.to_owned());
    let outcome = match guard.run(&script(path)) {
        Ok(reply) => interpret(&reply),
        Err(_) => Outcome::Unavailable,
    };
    if outcome != Outcome::Unavailable {
        // A reply only exists if the wrapper printed its exit marker after the script
        // finished, so the in-band removal has already run and a second device round
        // trip per poll would buy nothing.
        guard.confirm_removed();
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Fake {
        replies: Vec<Result<String, String>>,
        calls: Vec<String>,
    }

    impl Fake {
        fn new(replies: Vec<Result<String, String>>) -> Self {
            Self {
                replies,
                calls: Vec::new(),
            }
        }
    }

    impl Shell for Fake {
        fn run(&mut self, script: &str) -> Result<String, String> {
            self.calls.push(script.to_owned());
            if self.replies.is_empty() {
                return Ok("RAN=0".into());
            }
            self.replies.remove(0)
        }
    }

    fn probe_with(reply: Result<&str, &str>) -> (Outcome, Fake, String) {
        let path = path();
        let mut fake = Fake::new(vec![reply.map(str::to_owned).map_err(str::to_owned)]);
        let outcome = probe(&mut fake, &path);
        (outcome, fake, path)
    }

    #[test]
    fn a_successful_probe_reports_execution_and_removes_its_script() {
        let (outcome, fake, path) = probe_with(Ok("RAN=0"));
        assert_eq!(outcome, Outcome::Executed);
        assert_eq!(outcome.wire(), Some(true));
        assert!(
            path.starts_with(PREFIX)
                && path
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'/' || byte == b'-'),
            "generated path must be safe to interpolate: {path}"
        );
        assert_eq!(fake.calls.len(), 1, "the script removes itself in band");
        let script = &fake.calls[0];
        assert!(script.starts_with(&format!("umask 077; p={path};")), "{script}");
        for required in [
            "trap 'rm -f \"$p\"' EXIT HUP INT TERM",
            "printf '#!/system/bin/sh\\nexit 0\\n' > \"$p\"",
            "rm -f \"$p\"",
        ] {
            assert!(script.contains(required), "missing {required} in {script}");
        }
        assert_eq!(
            script.matches("rm -f \"$p\"").count(),
            2,
            "trap plus explicit removal, both on the created path: {script}"
        );
    }

    #[test]
    fn a_failed_write_is_unavailable_and_removes_the_partial_script() {
        let (outcome, fake, path) = probe_with(Ok("NO_SCRIPT"));
        assert_eq!(outcome, Outcome::Unavailable);
        assert_eq!(
            outcome.wire(),
            None,
            "a probe we could not write must not read as `false`"
        );
        assert_eq!(
            fake.calls,
            vec![script(&path), removal(&path)],
            "the partial file is removed before the probe returns"
        );
    }

    #[test]
    fn a_broken_transport_is_unavailable_and_removes_the_script() {
        let (outcome, fake, path) =
            probe_with(Err("Device command did not return its structured exit marker"));
        assert_eq!(outcome, Outcome::Unavailable);
        assert_eq!(outcome.wire(), None);
        assert_eq!(fake.calls, vec![script(&path), removal(&path)]);
    }

    #[test]
    fn an_unrecognised_reply_removes_the_script_and_stays_unknown() {
        let (outcome, fake, path) = probe_with(Ok("125"));
        assert_eq!(outcome, Outcome::Unavailable);
        assert_eq!(outcome.wire(), None);
        assert_eq!(fake.calls.last(), Some(&removal(&path)));
    }

    #[test]
    fn only_an_interpreter_status_reports_a_refusal() {
        assert_eq!(interpret("RAN=0"), Outcome::Executed);
        assert_eq!(interpret("RAN=0\n"), Outcome::Executed);
        assert_eq!(interpret("RAN=1"), Outcome::Refused);
        assert_eq!(interpret("RAN=126").wire(), Some(false));
        // `125` is the retired collapse: it used to arrive as `false`.
        for ambiguous in ["125", "", " ", "RAN=", "RAN=x", "NO_SCRIPT_TRUNC"] {
            assert_eq!(interpret(ambiguous), Outcome::Unavailable, "{ambiguous:?}");
        }
    }

    #[test]
    fn the_script_removes_the_file_before_it_reports_any_verdict() {
        // The disarm in `probe` is only sound while this ordering holds: a reply that
        // reached the host proves the removal line already ran on the device.
        let text = script(PREFIX);
        let removed_at = text.find("rm -f \"$p\"").expect("explicit removal");
        let verdict_at = text.find("printf 'RAN=%s'").expect("verdict");
        assert!(
            removed_at < verdict_at,
            "removal must precede the verdict: {text}"
        );
    }

    #[test]
    fn a_panic_between_the_write_and_the_verdict_still_removes_the_script() {
        let path = path();
        let mut fake = Fake::new(Vec::new());
        let hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        let unwound = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut guard = Guard::new(&mut fake, path.clone());
            let _ = guard.run(&script(&path));
            panic!("simulated host failure before the verdict arrived");
        }));
        std::panic::set_hook(hook);
        assert!(unwound.is_err());
        assert_eq!(
            fake.calls,
            vec![script(&path), removal(&path)],
            "Drop must remove the script while the host unwinds"
        );
    }

    #[test]
    fn an_empty_reply_removes_the_script_and_a_refusal_needs_no_second_command() {
        // An empty body means the shell said nothing: the file may well exist, so it goes.
        let (outcome, fake, path) = probe_with(Ok(""));
        assert_eq!(outcome, Outcome::Unavailable);
        assert_eq!(fake.calls, vec![script(&path), removal(&path)]);
        // A refusal is an answer, not a failure to answer: no cleanup round trip is issued.
        let (outcome, fake, _) = probe_with(Ok("RAN=126"));
        assert_eq!(outcome, Outcome::Refused);
        assert_eq!(fake.calls.len(), 1, "no cleanup command after a verdict");
    }
}
