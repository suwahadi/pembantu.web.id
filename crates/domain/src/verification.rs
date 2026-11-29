use std::fmt;
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VerificationStatus {
    Unverified,
    Verified,
    Rejected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Approve,
    Reject,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum VerificationError {
    #[error("status verifikasi tidak dikenal: {0}")]
    Unknown(String),
    #[error("data ini sudah {0}")]
    AlreadyDecided(&'static str),
    #[error("alasan penolakan wajib diisi")]
    MissingReason,
}

impl VerificationStatus {
    pub const ALL: [VerificationStatus; 3] = [
        VerificationStatus::Unverified,
        VerificationStatus::Verified,
        VerificationStatus::Rejected,
    ];

    pub fn code(self) -> &'static str {
        match self {
            VerificationStatus::Unverified => "unverified",
            VerificationStatus::Verified => "verified",
            VerificationStatus::Rejected => "rejected",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            VerificationStatus::Unverified => "Menunggu verifikasi",
            VerificationStatus::Verified => "Terverifikasi",
            VerificationStatus::Rejected => "Ditolak",
        }
    }

    pub fn review(
        self,
        decision: Decision,
        reason: &str,
    ) -> Result<VerificationStatus, VerificationError> {
        let target = match decision {
            Decision::Approve => VerificationStatus::Verified,
            Decision::Reject => VerificationStatus::Rejected,
        };
        if self == target {
            return Err(VerificationError::AlreadyDecided(target.label()));
        }
        if decision == Decision::Reject && reason.trim().is_empty() {
            return Err(VerificationError::MissingReason);
        }
        Ok(target)
    }
}

impl fmt::Display for VerificationStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

impl FromStr for VerificationStatus {
    type Err = VerificationError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        VerificationStatus::ALL
            .into_iter()
            .find(|status| status.code() == value)
            .ok_or_else(|| VerificationError::Unknown(value.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn approves_unverified_and_rejected() {
        assert_eq!(
            VerificationStatus::Unverified.review(Decision::Approve, ""),
            Ok(VerificationStatus::Verified)
        );
        assert_eq!(
            VerificationStatus::Rejected.review(Decision::Approve, ""),
            Ok(VerificationStatus::Verified)
        );
    }

    #[test]
    fn rejection_requires_reason() {
        assert_eq!(
            VerificationStatus::Unverified.review(Decision::Reject, "  "),
            Err(VerificationError::MissingReason)
        );
        assert_eq!(
            VerificationStatus::Verified.review(Decision::Reject, "Dokumen palsu"),
            Ok(VerificationStatus::Rejected)
        );
    }

    #[test]
    fn same_decision_twice_is_rejected() {
        assert!(
            VerificationStatus::Verified
                .review(Decision::Approve, "")
                .is_err()
        );
    }

    #[test]
    fn round_trips_codes() {
        for status in VerificationStatus::ALL {
            assert_eq!(status.code().parse::<VerificationStatus>(), Ok(status));
        }
    }
}
