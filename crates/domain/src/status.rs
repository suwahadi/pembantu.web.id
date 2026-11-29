use std::fmt;
use std::str::FromStr;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum StatusError {
    #[error("status tidak dikenal: {0}")]
    Unknown(String),
    #[error("perubahan status tidak diizinkan: {from} karena {trigger}")]
    NotAllowed {
        from: &'static str,
        trigger: &'static str,
    },
}

macro_rules! status_enum {
    ($name:ident { $($variant:ident => $code:literal, $label:literal),+ $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum $name {
            $($variant),+
        }

        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$variant),+];

            pub fn code(self) -> &'static str {
                match self {
                    $($name::$variant => $code),+
                }
            }

            pub fn label(self) -> &'static str {
                match self {
                    $($name::$variant => $label),+
                }
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(self.code())
            }
        }

        impl FromStr for $name {
            type Err = StatusError;

            fn from_str(value: &str) -> Result<Self, Self::Err> {
                $name::ALL
                    .iter()
                    .copied()
                    .find(|status| status.code() == value)
                    .ok_or_else(|| StatusError::Unknown(value.to_owned()))
            }
        }
    };
}

status_enum!(OrderStatus {
    PendingPayment => "pending_payment", "Menunggu Pembayaran",
    PaidEscrow => "paid_escrow", "Dibayar (Escrow)",
    InProgress => "in_progress", "Sedang Berjalan",
    CompletedByAgency => "completed_by_agency", "Selesai oleh Agency",
    Completed => "completed", "Selesai",
    Disputed => "disputed", "Dalam Sengketa",
    RefundPending => "refund_pending", "Menunggu Pengembalian Dana",
    PayoutPending => "payout_pending", "Menunggu Pencairan Dana",
    Refunded => "refunded", "Dana Dikembalikan",
    PartiallyRefunded => "partially_refunded", "Dana Dikembalikan Sebagian",
    Released => "released", "Dana Diteruskan ke Agency",
    Cancelled => "cancelled", "Dibatalkan",
});

status_enum!(ContractStatus {
    Draft => "draft", "Draf",
    SignedByVisitor => "signed_by_visitor", "Menunggu Persetujuan Agency",
    Active => "active", "Aktif",
    Rejected => "rejected", "Ditolak Agency",
    Expired => "expired", "Kedaluwarsa",
});

status_enum!(PaymentStatus {
    Initiated => "initiated", "Dibuat",
    Pending => "pending", "Menunggu Pembayaran",
    Settlement => "settlement", "Berhasil",
    Expire => "expire", "Kedaluwarsa",
    Cancel => "cancel", "Dibatalkan",
    Deny => "deny", "Ditolak",
    Refund => "refund", "Refund Gateway",
    Chargeback => "chargeback", "Chargeback",
    AmountMismatch => "amount_mismatch", "Nominal Tidak Cocok",
});

status_enum!(EscrowStatus {
    Hold => "hold", "Ditahan",
    Released => "released", "Diteruskan",
    Refunded => "refunded", "Dikembalikan",
    Split => "split", "Dibagi",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolution {
    FullRefund,
    FullRelease,
    Partial,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settlement {
    pub split: bool,
    pub counterpart_paid: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrderTrigger {
    PaymentSettled,
    PaymentFailed,
    VisitorCancelled,
    AgencyStarted,
    AgencyFinished,
    VisitorConfirmed,
    AutoConfirmed,
    AutoReleased,
    DisputeOpened,
    DisputeResolved(Resolution),
    DisputeRejected(OrderStatus),
    RefundPaid(Settlement),
    RefundCancelled,
    PayoutPaid(Settlement),
}

impl OrderTrigger {
    fn name(self) -> &'static str {
        match self {
            OrderTrigger::PaymentSettled => "pembayaran berhasil",
            OrderTrigger::PaymentFailed => "pembayaran gagal",
            OrderTrigger::VisitorCancelled => "dibatalkan pengunjung",
            OrderTrigger::AgencyStarted => "pekerjaan dimulai",
            OrderTrigger::AgencyFinished => "pekerjaan selesai",
            OrderTrigger::VisitorConfirmed => "konfirmasi pengunjung",
            OrderTrigger::AutoConfirmed => "konfirmasi otomatis",
            OrderTrigger::AutoReleased => "pelepasan otomatis",
            OrderTrigger::DisputeOpened => "dispute dibuka",
            OrderTrigger::DisputeResolved(_) => "dispute diputuskan",
            OrderTrigger::DisputeRejected(_) => "dispute ditolak",
            OrderTrigger::RefundPaid(_) => "refund dibayar",
            OrderTrigger::RefundCancelled => "refund dibatalkan",
            OrderTrigger::PayoutPaid(_) => "payout dibayar",
        }
    }
}

impl OrderStatus {
    pub fn is_terminal(self) -> bool {
        matches!(
            self,
            OrderStatus::Refunded
                | OrderStatus::PartiallyRefunded
                | OrderStatus::Released
                | OrderStatus::Cancelled
        )
    }

    pub fn is_disputable(self) -> bool {
        matches!(
            self,
            OrderStatus::PaidEscrow
                | OrderStatus::InProgress
                | OrderStatus::CompletedByAgency
                | OrderStatus::Completed
        )
    }

    pub fn transition(self, trigger: OrderTrigger) -> Result<OrderStatus, StatusError> {
        use OrderStatus as S;
        use OrderTrigger as T;
        let next = match (self, trigger) {
            (S::PendingPayment, T::PaymentSettled) => Some(S::PaidEscrow),
            (S::PendingPayment, T::PaymentFailed | T::VisitorCancelled) => Some(S::Cancelled),
            (S::PaidEscrow, T::AgencyStarted) => Some(S::InProgress),
            (S::InProgress, T::AgencyFinished) => Some(S::CompletedByAgency),
            (S::CompletedByAgency, T::VisitorConfirmed | T::AutoConfirmed) => Some(S::Completed),
            (S::Completed, T::AutoReleased) => Some(S::PayoutPending),
            (status, T::DisputeOpened) if status.is_disputable() => Some(S::Disputed),
            (S::Disputed, T::DisputeResolved(Resolution::FullRelease)) => Some(S::PayoutPending),
            (S::Disputed, T::DisputeResolved(_)) => Some(S::RefundPending),
            (S::Disputed, T::DisputeRejected(previous)) if previous.is_disputable() => {
                Some(previous)
            }
            (S::RefundPending, T::RefundPaid(settlement)) => Some(after_refund_paid(settlement)),
            (S::RefundPending, T::RefundCancelled) => Some(S::Disputed),
            (S::RefundPending, T::PayoutPaid(Settlement { split: true, .. })) => {
                Some(S::RefundPending)
            }
            (S::PayoutPending, T::PayoutPaid(settlement)) => Some(after_payout_paid(settlement)),
            _ => None,
        };
        next.ok_or(StatusError::NotAllowed {
            from: self.code(),
            trigger: trigger.name(),
        })
    }
}

fn after_refund_paid(settlement: Settlement) -> OrderStatus {
    match (settlement.split, settlement.counterpart_paid) {
        (false, _) => OrderStatus::Refunded,
        (true, false) => OrderStatus::PayoutPending,
        (true, true) => OrderStatus::PartiallyRefunded,
    }
}

fn after_payout_paid(settlement: Settlement) -> OrderStatus {
    if settlement.split {
        OrderStatus::PartiallyRefunded
    } else {
        OrderStatus::Released
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContractTrigger {
    VisitorSigned,
    AgencySigned,
    AgencyRejected,
    Expired,
}

impl ContractStatus {
    pub fn transition(self, trigger: ContractTrigger) -> Result<ContractStatus, StatusError> {
        use ContractStatus as S;
        use ContractTrigger as T;
        let next = match (self, trigger) {
            (S::Draft, T::VisitorSigned) => Some(S::SignedByVisitor),
            (S::SignedByVisitor, T::AgencySigned) => Some(S::Active),
            (S::SignedByVisitor, T::AgencyRejected) => Some(S::Rejected),
            (S::Draft | S::SignedByVisitor, T::Expired) => Some(S::Expired),
            _ => None,
        };
        next.ok_or(StatusError::NotAllowed {
            from: self.code(),
            trigger: match trigger {
                T::VisitorSigned => "tanda tangan pengunjung",
                T::AgencySigned => "tanda tangan agency",
                T::AgencyRejected => "penolakan agency",
                T::Expired => "kedaluwarsa",
            },
        })
    }
}

impl PaymentStatus {
    pub fn is_final(self) -> bool {
        !matches!(self, PaymentStatus::Initiated | PaymentStatus::Pending)
    }

    pub fn is_failure(self) -> bool {
        matches!(
            self,
            PaymentStatus::Expire | PaymentStatus::Cancel | PaymentStatus::Deny
        )
    }

    pub fn can_move_to(self, next: PaymentStatus) -> bool {
        use PaymentStatus as P;
        match (self, next) {
            (P::Initiated, _) => next != P::Initiated,
            (P::Pending, _) => !matches!(next, P::Initiated | P::Pending),
            (P::Settlement, P::Refund | P::Chargeback) => true,
            _ => false,
        }
    }
}

impl EscrowStatus {
    pub fn reopen(self) -> Result<EscrowStatus, StatusError> {
        if self == EscrowStatus::Refunded {
            Ok(EscrowStatus::Hold)
        } else {
            Err(StatusError::NotAllowed {
                from: self.code(),
                trigger: "pembatalan refund",
            })
        }
    }

    pub fn settle(self, resolution: Resolution) -> Result<EscrowStatus, StatusError> {
        if self != EscrowStatus::Hold {
            return Err(StatusError::NotAllowed {
                from: self.code(),
                trigger: "keputusan escrow",
            });
        }
        Ok(match resolution {
            Resolution::FullRefund => EscrowStatus::Refunded,
            Resolution::FullRelease => EscrowStatus::Released,
            Resolution::Partial => EscrowStatus::Split,
        })
    }
}

status_enum!(DisputeStatus {
    Open => "open", "Dibuka",
    Investigating => "investigating", "Sedang Ditinjau",
    Resolved => "resolved", "Diputuskan",
    Rejected => "rejected", "Ditolak",
});

status_enum!(RefundStatus {
    Queued => "queued", "Dalam Antrean",
    Processing => "processing", "Diproses",
    Paid => "paid", "Sudah Ditransfer",
    Cancelled => "cancelled", "Dibatalkan",
});

status_enum!(PayoutStatus {
    Queued => "queued", "Dalam Antrean",
    Processing => "processing", "Diproses",
    Paid => "paid", "Sudah Ditransfer",
    Failed => "failed", "Gagal",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisputeTrigger {
    StartInvestigation,
    Resolve,
    Reject,
    Reopen,
}

impl DisputeStatus {
    pub fn is_active(self) -> bool {
        matches!(self, DisputeStatus::Open | DisputeStatus::Investigating)
    }

    pub fn transition(self, trigger: DisputeTrigger) -> Result<DisputeStatus, StatusError> {
        use DisputeStatus as S;
        use DisputeTrigger as T;
        let next = match (self, trigger) {
            (S::Open, T::StartInvestigation) => Some(S::Investigating),
            (S::Open | S::Investigating, T::Resolve) => Some(S::Resolved),
            (S::Open | S::Investigating, T::Reject) => Some(S::Rejected),
            (S::Resolved, T::Reopen) => Some(S::Investigating),
            _ => None,
        };
        next.ok_or(StatusError::NotAllowed {
            from: self.code(),
            trigger: match trigger {
                T::StartInvestigation => "mulai peninjauan",
                T::Resolve => "keputusan dispute",
                T::Reject => "penolakan dispute",
                T::Reopen => "pembukaan ulang dispute",
            },
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferTrigger {
    StartProcessing,
    MarkPaid,
    Cancel,
    MarkFailed,
    Retry,
}

impl TransferTrigger {
    fn name(self) -> &'static str {
        match self {
            TransferTrigger::StartProcessing => "mulai proses transfer",
            TransferTrigger::MarkPaid => "tandai sudah ditransfer",
            TransferTrigger::Cancel => "pembatalan",
            TransferTrigger::MarkFailed => "tandai gagal",
            TransferTrigger::Retry => "antrekan ulang",
        }
    }
}

impl RefundStatus {
    pub fn transition(self, trigger: TransferTrigger) -> Result<RefundStatus, StatusError> {
        use RefundStatus as S;
        use TransferTrigger as T;
        let next = match (self, trigger) {
            (S::Queued, T::StartProcessing) => Some(S::Processing),
            (S::Queued | S::Processing, T::MarkPaid) => Some(S::Paid),
            (S::Queued | S::Processing, T::Cancel) => Some(S::Cancelled),
            _ => None,
        };
        next.ok_or(StatusError::NotAllowed {
            from: self.code(),
            trigger: trigger.name(),
        })
    }
}

impl PayoutStatus {
    pub fn transition(self, trigger: TransferTrigger) -> Result<PayoutStatus, StatusError> {
        use PayoutStatus as S;
        use TransferTrigger as T;
        let next = match (self, trigger) {
            (S::Queued, T::StartProcessing) => Some(S::Processing),
            (S::Queued | S::Processing, T::MarkPaid) => Some(S::Paid),
            (S::Processing, T::MarkFailed) => Some(S::Failed),
            (S::Failed, T::Retry) => Some(S::Queued),
            _ => None,
        };
        next.ok_or(StatusError::NotAllowed {
            from: self.code(),
            trigger: trigger.name(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn happy_path_reaches_released() -> Result<(), StatusError> {
        let status = OrderStatus::PendingPayment
            .transition(OrderTrigger::PaymentSettled)?
            .transition(OrderTrigger::AgencyStarted)?
            .transition(OrderTrigger::AgencyFinished)?
            .transition(OrderTrigger::VisitorConfirmed)?
            .transition(OrderTrigger::AutoReleased)?
            .transition(OrderTrigger::PayoutPaid(Settlement {
                split: false,
                counterpart_paid: false,
            }))?;
        assert_eq!(status, OrderStatus::Released);
        assert!(status.is_terminal());
        Ok(())
    }

    #[test]
    fn cannot_skip_payment() {
        assert!(
            OrderStatus::PendingPayment
                .transition(OrderTrigger::AgencyStarted)
                .is_err()
        );
        assert!(
            OrderStatus::Cancelled
                .transition(OrderTrigger::PaymentSettled)
                .is_err()
        );
        assert!(
            OrderStatus::PaidEscrow
                .transition(OrderTrigger::VisitorCancelled)
                .is_err()
        );
    }

    #[test]
    fn dispute_rejection_returns_to_previous_status() -> Result<(), StatusError> {
        let disputed = OrderStatus::InProgress.transition(OrderTrigger::DisputeOpened)?;
        assert_eq!(
            disputed.transition(OrderTrigger::DisputeRejected(OrderStatus::InProgress))?,
            OrderStatus::InProgress
        );
        assert!(
            disputed
                .transition(OrderTrigger::DisputeRejected(OrderStatus::Released))
                .is_err()
        );
        Ok(())
    }

    #[test]
    fn partial_settlement_finishes_after_both_transfers() -> Result<(), StatusError> {
        let pending =
            OrderStatus::Disputed.transition(OrderTrigger::DisputeResolved(Resolution::Partial))?;
        assert_eq!(pending, OrderStatus::RefundPending);
        let refund_first = pending.transition(OrderTrigger::RefundPaid(Settlement {
            split: true,
            counterpart_paid: false,
        }))?;
        assert_eq!(refund_first, OrderStatus::PayoutPending);
        let done = refund_first.transition(OrderTrigger::PayoutPaid(Settlement {
            split: true,
            counterpart_paid: true,
        }))?;
        assert_eq!(done, OrderStatus::PartiallyRefunded);

        let payout_first = pending.transition(OrderTrigger::PayoutPaid(Settlement {
            split: true,
            counterpart_paid: false,
        }))?;
        assert_eq!(payout_first, OrderStatus::RefundPending);
        let done = payout_first.transition(OrderTrigger::RefundPaid(Settlement {
            split: true,
            counterpart_paid: true,
        }))?;
        assert_eq!(done, OrderStatus::PartiallyRefunded);
        Ok(())
    }

    #[test]
    fn full_refund_and_release_paths() -> Result<(), StatusError> {
        let refund = OrderStatus::Disputed
            .transition(OrderTrigger::DisputeResolved(Resolution::FullRefund))?;
        assert_eq!(
            refund.transition(OrderTrigger::RefundPaid(Settlement {
                split: false,
                counterpart_paid: false
            }))?,
            OrderStatus::Refunded
        );
        assert_eq!(
            refund.transition(OrderTrigger::RefundCancelled)?,
            OrderStatus::Disputed
        );
        let release = OrderStatus::Disputed
            .transition(OrderTrigger::DisputeResolved(Resolution::FullRelease))?;
        assert_eq!(release, OrderStatus::PayoutPending);
        Ok(())
    }

    #[test]
    fn contract_needs_both_signatures() -> Result<(), StatusError> {
        let signed = ContractStatus::Draft.transition(ContractTrigger::VisitorSigned)?;
        assert_eq!(
            signed.transition(ContractTrigger::AgencySigned)?,
            ContractStatus::Active
        );
        assert!(
            ContractStatus::Draft
                .transition(ContractTrigger::AgencySigned)
                .is_err()
        );
        assert!(
            ContractStatus::Active
                .transition(ContractTrigger::Expired)
                .is_err()
        );
        Ok(())
    }

    #[test]
    fn payment_status_rules() {
        assert!(PaymentStatus::Pending.can_move_to(PaymentStatus::Settlement));
        assert!(PaymentStatus::Settlement.can_move_to(PaymentStatus::Chargeback));
        assert!(!PaymentStatus::Settlement.can_move_to(PaymentStatus::Expire));
        assert!(!PaymentStatus::Expire.can_move_to(PaymentStatus::Settlement));
        assert!(PaymentStatus::Cancel.is_failure());
    }

    #[test]
    fn escrow_settles_only_from_hold() {
        assert_eq!(
            EscrowStatus::Hold.settle(Resolution::Partial),
            Ok(EscrowStatus::Split)
        );
        assert!(
            EscrowStatus::Released
                .settle(Resolution::FullRefund)
                .is_err()
        );
    }

    #[test]
    fn codes_round_trip() {
        for status in OrderStatus::ALL {
            assert_eq!(status.code().parse::<OrderStatus>(), Ok(*status));
        }
        for status in PaymentStatus::ALL {
            assert_eq!(status.code().parse::<PaymentStatus>(), Ok(*status));
        }
    }

    #[test]
    fn dispute_transitions() -> Result<(), StatusError> {
        let investigating = DisputeStatus::Open.transition(DisputeTrigger::StartInvestigation)?;
        assert_eq!(
            investigating.transition(DisputeTrigger::Resolve)?,
            DisputeStatus::Resolved
        );
        assert!(
            DisputeStatus::Resolved
                .transition(DisputeTrigger::Reject)
                .is_err()
        );
        assert!(!DisputeStatus::Rejected.is_active());
        assert_eq!(
            DisputeStatus::Resolved.transition(DisputeTrigger::Reopen)?,
            DisputeStatus::Investigating
        );
        assert_eq!(EscrowStatus::Refunded.reopen()?, EscrowStatus::Hold);
        assert!(EscrowStatus::Split.reopen().is_err());
        Ok(())
    }

    #[test]
    fn transfer_transitions() -> Result<(), StatusError> {
        assert_eq!(
            RefundStatus::Queued.transition(TransferTrigger::MarkPaid)?,
            RefundStatus::Paid
        );
        assert!(
            RefundStatus::Paid
                .transition(TransferTrigger::Cancel)
                .is_err()
        );
        let failed = PayoutStatus::Processing.transition(TransferTrigger::MarkFailed)?;
        assert_eq!(
            failed.transition(TransferTrigger::Retry)?,
            PayoutStatus::Queued
        );
        assert!(
            PayoutStatus::Queued
                .transition(TransferTrigger::MarkFailed)
                .is_err()
        );
        assert!(
            PayoutStatus::Paid
                .transition(TransferTrigger::MarkPaid)
                .is_err()
        );
        Ok(())
    }
}
