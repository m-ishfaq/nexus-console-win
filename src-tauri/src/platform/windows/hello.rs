//! Windows Hello through the WinRT `UserConsentVerifier`.
//!
//! The PIN / fingerprint / face data never leaves Windows: this module asks the
//! OS to verify the signed-in user and reads back a yes/no result. Both calls
//! are blocking (`.join()` waits for the WinRT operation), so callers must run
//! them on a blocking thread — never the UI thread — and must not hold the
//! app-lock mutex while the system dialog is on screen.
//!
//! COM is initialized automatically by the `windows` crate's activation-factory
//! cache (`CoIncrementMTAUsage`) the first time either static method is used.

use windows::Security::Credentials::UI::{
    UserConsentVerificationResult, UserConsentVerifier, UserConsentVerifierAvailability,
};

use crate::platform::{HelloAvailability, HelloOutcome};

pub fn availability() -> HelloAvailability {
    let Ok(operation) = UserConsentVerifier::CheckAvailabilityAsync() else {
        return HelloAvailability::Unsupported;
    };
    match operation.join() {
        Ok(value) => map_availability(value),
        Err(_) => HelloAvailability::Unsupported,
    }
}

pub fn verify(message: &str) -> HelloOutcome {
    let Ok(operation) = UserConsentVerifier::RequestVerificationAsync(&message.into()) else {
        return HelloOutcome::Unsupported;
    };
    match operation.join() {
        Ok(value) => map_result(value),
        Err(_) => HelloOutcome::Failed,
    }
}

fn map_availability(value: UserConsentVerifierAvailability) -> HelloAvailability {
    if value == UserConsentVerifierAvailability::Available {
        HelloAvailability::Available
    } else if value == UserConsentVerifierAvailability::DeviceNotPresent {
        HelloAvailability::DeviceNotPresent
    } else if value == UserConsentVerifierAvailability::NotConfiguredForUser {
        HelloAvailability::NotConfiguredForUser
    } else if value == UserConsentVerifierAvailability::DisabledByPolicy {
        HelloAvailability::DisabledByPolicy
    } else if value == UserConsentVerifierAvailability::DeviceBusy {
        HelloAvailability::DeviceBusy
    } else {
        // The metadata can gain new values; treat an unknown one as "not usable"
        // rather than guessing it is available.
        HelloAvailability::Unsupported
    }
}

fn map_result(value: UserConsentVerificationResult) -> HelloOutcome {
    if value == UserConsentVerificationResult::Verified {
        HelloOutcome::Verified
    } else if value == UserConsentVerificationResult::Canceled {
        HelloOutcome::Canceled
    } else if value == UserConsentVerificationResult::RetriesExhausted {
        HelloOutcome::RetriesExhausted
    } else if value == UserConsentVerificationResult::DeviceNotPresent
        || value == UserConsentVerificationResult::NotConfiguredForUser
        || value == UserConsentVerificationResult::DisabledByPolicy
        || value == UserConsentVerificationResult::DeviceBusy
    {
        HelloOutcome::DeviceUnavailable
    } else {
        HelloOutcome::Failed
    }
}
