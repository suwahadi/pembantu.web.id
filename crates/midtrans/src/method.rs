use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaymentMethod {
    Bca,
    Bni,
    Bri,
    Permata,
    Mandiri,
    Gopay,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[error("metode pembayaran tidak dikenal: {0}")]
pub struct UnknownMethod(pub String);

impl PaymentMethod {
    pub const ALL: [PaymentMethod; 6] = [
        PaymentMethod::Bca,
        PaymentMethod::Bni,
        PaymentMethod::Bri,
        PaymentMethod::Mandiri,
        PaymentMethod::Permata,
        PaymentMethod::Gopay,
    ];

    pub fn code(self) -> &'static str {
        match self {
            PaymentMethod::Bca => "bca",
            PaymentMethod::Bni => "bni",
            PaymentMethod::Bri => "bri",
            PaymentMethod::Permata => "permata",
            PaymentMethod::Mandiri => "mandiri",
            PaymentMethod::Gopay => "gopay",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            PaymentMethod::Bca => "BCA Virtual Account",
            PaymentMethod::Bni => "BNI Virtual Account",
            PaymentMethod::Bri => "BRI Virtual Account",
            PaymentMethod::Permata => "Permata Virtual Account",
            PaymentMethod::Mandiri => "Mandiri Bill Payment",
            PaymentMethod::Gopay => "GoPay / QRIS",
        }
    }

    pub fn payment_type(self) -> &'static str {
        match self {
            PaymentMethod::Bca
            | PaymentMethod::Bni
            | PaymentMethod::Bri
            | PaymentMethod::Permata => "bank_transfer",
            PaymentMethod::Mandiri => "echannel",
            PaymentMethod::Gopay => "gopay",
        }
    }

    pub fn is_virtual_account(self) -> bool {
        self.payment_type() == "bank_transfer"
    }
}

impl FromStr for PaymentMethod {
    type Err = UnknownMethod;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        PaymentMethod::ALL
            .into_iter()
            .find(|method| method.code() == value)
            .ok_or_else(|| UnknownMethod(value.to_owned()))
    }
}
