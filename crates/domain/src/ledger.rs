use std::fmt;

use crate::money::MoneyIdr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Account {
    ExternalMidtrans,
    EscrowHold,
    PlatformRevenue,
    AgencyPayable(i64),
    CustomerRefundable(i64),
    ExternalBankOut,
}

impl fmt::Display for Account {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Account::ExternalMidtrans => f.write_str("external:midtrans"),
            Account::EscrowHold => f.write_str("escrow:hold"),
            Account::PlatformRevenue => f.write_str("platform:revenue"),
            Account::AgencyPayable(id) => write!(f, "agency:{id}:payable"),
            Account::CustomerRefundable(id) => write!(f, "customer:{id}:refundable"),
            Account::ExternalBankOut => f.write_str("external:bank_out"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefType {
    Order,
    Refund,
    Payout,
}

impl RefType {
    pub fn code(self) -> &'static str {
        match self {
            RefType::Order => "order",
            RefType::Refund => "refund",
            RefType::Payout => "payout",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub key: String,
    pub debit: Account,
    pub credit: Account,
    pub amount: MoneyIdr,
    pub ref_type: RefType,
    pub ref_id: i64,
    pub description: String,
}

impl Entry {
    fn order(
        order_id: i64,
        suffix: &str,
        debit: Account,
        credit: Account,
        amount: MoneyIdr,
        description: String,
    ) -> Self {
        Self {
            key: format!("ORDER:{order_id}:{suffix}"),
            debit,
            credit,
            amount,
            ref_type: RefType::Order,
            ref_id: order_id,
            description,
        }
    }
}

pub fn settlement(order_id: i64, order_code: &str, total: MoneyIdr) -> Vec<Entry> {
    vec![Entry::order(
        order_id,
        "SETTLEMENT",
        Account::ExternalMidtrans,
        Account::EscrowHold,
        total,
        format!("Pembayaran order {order_code} masuk escrow"),
    )]
}

pub fn full_release(
    order_id: i64,
    order_code: &str,
    agency_id: i64,
    agency_amount: MoneyIdr,
    fee: MoneyIdr,
) -> Vec<Entry> {
    non_zero(vec![
        Entry::order(
            order_id,
            "RELEASE:AGENCY",
            Account::EscrowHold,
            Account::AgencyPayable(agency_id),
            agency_amount,
            format!("Dana order {order_code} diteruskan ke agency"),
        ),
        Entry::order(
            order_id,
            "RELEASE:FEE",
            Account::EscrowHold,
            Account::PlatformRevenue,
            fee,
            format!("Biaya platform order {order_code}"),
        ),
    ])
}

pub fn full_refund(
    order_id: i64,
    order_code: &str,
    visitor_id: i64,
    total: MoneyIdr,
) -> Vec<Entry> {
    non_zero(vec![Entry::order(
        order_id,
        "REFUND",
        Account::EscrowHold,
        Account::CustomerRefundable(visitor_id),
        total,
        format!("Dana order {order_code} dikembalikan ke pengunjung"),
    )])
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SplitAmounts {
    pub refund: MoneyIdr,
    pub fee: MoneyIdr,
    pub agency: MoneyIdr,
}

pub fn split(
    order_id: i64,
    order_code: &str,
    visitor_id: i64,
    agency_id: i64,
    amounts: SplitAmounts,
) -> Vec<Entry> {
    non_zero(vec![
        Entry::order(
            order_id,
            "SPLIT:REFUND",
            Account::EscrowHold,
            Account::CustomerRefundable(visitor_id),
            amounts.refund,
            format!("Sebagian dana order {order_code} dikembalikan ke pengunjung"),
        ),
        Entry::order(
            order_id,
            "SPLIT:FEE",
            Account::EscrowHold,
            Account::PlatformRevenue,
            amounts.fee,
            format!("Biaya platform order {order_code}"),
        ),
        Entry::order(
            order_id,
            "SPLIT:AGENCY",
            Account::EscrowHold,
            Account::AgencyPayable(agency_id),
            amounts.agency,
            format!("Sebagian dana order {order_code} diteruskan ke agency"),
        ),
    ])
}

pub fn refund_paid(refund_id: i64, visitor_id: i64, amount: MoneyIdr) -> Entry {
    Entry {
        key: format!("REFUND:{refund_id}:PAID"),
        debit: Account::CustomerRefundable(visitor_id),
        credit: Account::ExternalBankOut,
        amount,
        ref_type: RefType::Refund,
        ref_id: refund_id,
        description: "Refund ditransfer ke pengunjung".to_owned(),
    }
}

pub fn refund_cancelled(refund_id: i64, visitor_id: i64, amount: MoneyIdr) -> Entry {
    Entry {
        key: format!("REFUND:{refund_id}:CANCEL"),
        debit: Account::CustomerRefundable(visitor_id),
        credit: Account::EscrowHold,
        amount,
        ref_type: RefType::Refund,
        ref_id: refund_id,
        description: "Refund dibatalkan, dana kembali ke escrow".to_owned(),
    }
}

pub fn payout_paid(payout_id: i64, agency_id: i64, amount: MoneyIdr) -> Entry {
    Entry {
        key: format!("PAYOUT:{payout_id}:PAID"),
        debit: Account::AgencyPayable(agency_id),
        credit: Account::ExternalBankOut,
        amount,
        ref_type: RefType::Payout,
        ref_id: payout_id,
        description: "Payout ditransfer ke agency".to_owned(),
    }
}

fn non_zero(entries: Vec<Entry>) -> Vec<Entry> {
    entries
        .into_iter()
        .filter(|entry| !entry.amount.is_zero())
        .collect()
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    fn money(amount: i64) -> MoneyIdr {
        MoneyIdr::new(amount).unwrap_or_default()
    }

    fn balances(entries: &[Entry]) -> HashMap<String, i64> {
        let mut map = HashMap::new();
        for entry in entries {
            *map.entry(entry.debit.to_string()).or_insert(0) -= entry.amount.amount();
            *map.entry(entry.credit.to_string()).or_insert(0) += entry.amount.amount();
        }
        map
    }

    #[test]
    fn account_codes_match_prd() {
        assert_eq!(Account::AgencyPayable(7).to_string(), "agency:7:payable");
        assert_eq!(
            Account::CustomerRefundable(3).to_string(),
            "customer:3:refundable"
        );
        assert_eq!(Account::EscrowHold.to_string(), "escrow:hold");
    }

    #[test]
    fn settle_then_release_empties_escrow() {
        let mut entries = settlement(1, "PBT-1", money(1_000_000));
        entries.extend(full_release(1, "PBT-1", 9, money(950_000), money(50_000)));
        let map = balances(&entries);
        assert_eq!(map.get("escrow:hold"), Some(&0));
        assert_eq!(map.get("agency:9:payable"), Some(&950_000));
        assert_eq!(map.get("platform:revenue"), Some(&50_000));
        assert_eq!(map.values().sum::<i64>(), 0);
    }

    #[test]
    fn split_skips_zero_amounts_and_keys_are_unique() {
        let entries = split(
            5,
            "PBT-5",
            2,
            9,
            SplitAmounts {
                refund: money(1_000_000),
                fee: MoneyIdr::ZERO,
                agency: MoneyIdr::ZERO,
            },
        );
        assert_eq!(entries.len(), 1);
        assert_eq!(
            entries.first().map(|e| e.key.as_str()),
            Some("ORDER:5:SPLIT:REFUND")
        );
    }

    #[test]
    fn refund_cancel_returns_money_to_escrow() {
        let mut entries = full_refund(4, "PBT-4", 2, money(500_000));
        entries.push(refund_cancelled(11, 2, money(500_000)));
        let map = balances(&entries);
        assert_eq!(map.get("customer:2:refundable"), Some(&0));
        assert_eq!(map.get("escrow:hold"), Some(&0));
    }
}
