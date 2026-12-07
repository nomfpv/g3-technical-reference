//! Toolya's pure enable plan. No USB, subprocesses, ADB server or networking.
//!
//! This backend uses its own upstream packet dialect. It must not be encoded
//! through g3-duml or used to rename that codec's opaque header bytes.
#![forbid(unsafe_code)]

/// Source revision reviewed and vendored in this workspace.
pub const UPSTREAM_COMMIT: &str = "62ad6ab50431ee711fc8c3356bfe6cfcd58458cf";
/// Upstream's additional attribution notice; preserve in version/about output.
pub const ATTRIBUTION: &str = "toolya — https://toolya.dev";

/// A plan is an attempt, never evidence of a verified device session.
/// Candidate scanning is excluded unless the caller explicitly selects it.
pub fn enable_plan(include_fallback_scan: bool) -> toolya_core::EnablePlan {
    let mut plan = toolya_core::enable_plan();
    if !include_fallback_scan {
        plan.candidates.clear();
    }
    plan
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_attempt_excludes_mutating_fallback_scan() {
        let plan = enable_plan(false);
        assert!(plan.candidates.is_empty());
        // Upstream's known packet is a regression fixture, not device proof.
        assert_eq!(
            plan.enable,
            [0x55, 0x0e, 0x04, 0x66, 0x2a, 0x1b, 0x11, 0x27, 0x40, 0x07, 0x64, 0x01, 0x34, 0x9d]
        );
    }

    #[test]
    fn fallback_requires_explicit_selection() {
        assert_eq!(enable_plan(true).candidates.len(), 16);
    }
}
