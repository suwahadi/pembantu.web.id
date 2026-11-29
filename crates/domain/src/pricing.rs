use chrono::{Datelike, NaiveDate};

use crate::money::{MoneyError, MoneyIdr};
use crate::worker::PricingType;

pub const BASIS_POINTS: i64 = 10_000;
pub const DEFAULT_FEE_BPS: i64 = 500;
pub const HOURS_PER_DAY: u32 = 8;
pub const DAYS_PER_WEEK: u32 = 7;
const MONTHS_PER_YEAR: i32 = 12;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum PricingError {
    #[error("tanggal selesai tidak boleh sebelum tanggal mulai")]
    InvalidRange,
    #[error("durasi minimal untuk skema ini adalah {0} {1}")]
    BelowMinimum(i32, &'static str),
    #[error("durasi maksimal untuk skema ini adalah {0} {1}")]
    AboveMaximum(i32, &'static str),
    #[error("persentase biaya platform tidak valid")]
    InvalidFee,
    #[error(transparent)]
    Money(#[from] MoneyError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PricingRule {
    pub pricing_type: PricingType,
    pub unit_price: MoneyIdr,
    pub min_order: MoneyIdr,
    pub min_duration: Option<i32>,
    pub max_duration: Option<i32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuoteRequest {
    pub rule: PricingRule,
    pub area_fee: MoneyIdr,
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
    pub fee_bps: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PriceQuote {
    pub pricing_type: PricingType,
    pub unit_count: u32,
    pub unit_price: MoneyIdr,
    pub service_subtotal: MoneyIdr,
    pub area_fee: MoneyIdr,
    pub total: MoneyIdr,
    pub platform_fee: MoneyIdr,
    pub agency_amount: MoneyIdr,
}

pub fn unit_count(
    pricing_type: PricingType,
    start: NaiveDate,
    end: NaiveDate,
) -> Result<u32, PricingError> {
    if end < start {
        return Err(PricingError::InvalidRange);
    }
    let days =
        u32::try_from((end - start).num_days() + 1).map_err(|_| PricingError::InvalidRange)?;
    Ok(match pricing_type {
        PricingType::Hourly => days.saturating_mul(HOURS_PER_DAY),
        PricingType::Daily => days,
        PricingType::Weekly => days.div_ceil(DAYS_PER_WEEK),
        PricingType::Monthly => months_touched(start, end),
    })
}

fn months_touched(start: NaiveDate, end: NaiveDate) -> u32 {
    let start_index = start.year() * MONTHS_PER_YEAR + i32::try_from(start.month0()).unwrap_or(0);
    let end_index = end.year() * MONTHS_PER_YEAR + i32::try_from(end.month0()).unwrap_or(0);
    u32::try_from(end_index - start_index + 1)
        .unwrap_or(1)
        .max(1)
}

pub fn platform_fee(amount: MoneyIdr, fee_bps: i64) -> Result<MoneyIdr, PricingError> {
    if !(0..=BASIS_POINTS).contains(&fee_bps) {
        return Err(PricingError::InvalidFee);
    }
    let fee = i128::from(amount.amount()) * i128::from(fee_bps) / i128::from(BASIS_POINTS);
    let fee = i64::try_from(fee).map_err(|_| MoneyError::Overflow)?;
    Ok(MoneyIdr::new(fee)?)
}

pub fn split_after_fee(
    amount: MoneyIdr,
    fee_bps: i64,
) -> Result<(MoneyIdr, MoneyIdr), PricingError> {
    let fee = platform_fee(amount, fee_bps)?;
    let remainder = MoneyIdr::new(amount.amount() - fee.amount())?;
    Ok((fee, remainder))
}

pub fn quote(request: QuoteRequest) -> Result<PriceQuote, PricingError> {
    let rule = request.rule;
    let units = unit_count(rule.pricing_type, request.start_date, request.end_date)?;
    let unit_label = rule.pricing_type.unit();
    let units_i32 = i32::try_from(units).unwrap_or(i32::MAX);
    if let Some(min) = rule.min_duration
        && units_i32 < min
    {
        return Err(PricingError::BelowMinimum(min, unit_label));
    }
    if let Some(max) = rule.max_duration
        && units_i32 > max
    {
        return Err(PricingError::AboveMaximum(max, unit_label));
    }
    let service_subtotal = rule.unit_price.checked_mul(units)?.max(rule.min_order);
    let total = service_subtotal.checked_add(request.area_fee)?;
    let (platform_fee, agency_amount) = split_after_fee(total, request.fee_bps)?;
    Ok(PriceQuote {
        pricing_type: rule.pricing_type,
        unit_count: units,
        unit_price: rule.unit_price,
        service_subtotal,
        area_fee: request.area_fee,
        total,
        platform_fee,
        agency_amount,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap_or_default()
    }

    fn money(amount: i64) -> MoneyIdr {
        MoneyIdr::new(amount).unwrap_or_default()
    }

    fn rule(pricing_type: PricingType, price: i64) -> PricingRule {
        PricingRule {
            pricing_type,
            unit_price: money(price),
            min_order: MoneyIdr::ZERO,
            min_duration: None,
            max_duration: None,
        }
    }

    #[test]
    fn counts_units_per_scheme() -> Result<(), PricingError> {
        let start = date(2026, 12, 1);
        let end = date(2026, 12, 10);
        assert_eq!(unit_count(PricingType::Daily, start, end)?, 10);
        assert_eq!(unit_count(PricingType::Hourly, start, end)?, 80);
        assert_eq!(unit_count(PricingType::Weekly, start, end)?, 2);
        assert_eq!(unit_count(PricingType::Monthly, start, end)?, 1);
        assert_eq!(
            unit_count(PricingType::Monthly, date(2026, 12, 20), date(2027, 2, 5))?,
            3
        );
        assert_eq!(
            unit_count(PricingType::Daily, end, start),
            Err(PricingError::InvalidRange)
        );
        Ok(())
    }

    #[test]
    fn quote_adds_area_fee_and_splits_platform_fee() -> Result<(), PricingError> {
        let result = quote(QuoteRequest {
            rule: rule(PricingType::Monthly, 3_500_000),
            area_fee: money(50_000),
            start_date: date(2026, 12, 1),
            end_date: date(2027, 1, 31),
            fee_bps: DEFAULT_FEE_BPS,
        })?;
        assert_eq!(result.unit_count, 2);
        assert_eq!(result.service_subtotal, money(7_000_000));
        assert_eq!(result.total, money(7_050_000));
        assert_eq!(result.platform_fee, money(352_500));
        assert_eq!(result.agency_amount, money(6_697_500));
        Ok(())
    }

    #[test]
    fn fee_rounds_down_without_losing_rupiah() -> Result<(), PricingError> {
        let (fee, rest) = split_after_fee(money(150_019), DEFAULT_FEE_BPS)?;
        assert_eq!(fee, money(7_500));
        assert_eq!(fee.amount() + rest.amount(), 150_019);
        assert_eq!(
            platform_fee(money(100), 10_001),
            Err(PricingError::InvalidFee)
        );
        Ok(())
    }

    #[test]
    fn minimum_order_and_duration_limits_apply() {
        let mut limited = rule(PricingType::Daily, 100_000);
        limited.min_order = money(500_000);
        let small = quote(QuoteRequest {
            rule: limited,
            area_fee: MoneyIdr::ZERO,
            start_date: date(2026, 12, 1),
            end_date: date(2026, 12, 2),
            fee_bps: DEFAULT_FEE_BPS,
        });
        assert_eq!(small.map(|q| q.service_subtotal), Ok(money(500_000)));

        limited.min_duration = Some(3);
        let too_short = quote(QuoteRequest {
            rule: limited,
            area_fee: MoneyIdr::ZERO,
            start_date: date(2026, 12, 1),
            end_date: date(2026, 12, 2),
            fee_bps: DEFAULT_FEE_BPS,
        });
        assert_eq!(too_short, Err(PricingError::BelowMinimum(3, "hari")));
    }
}
