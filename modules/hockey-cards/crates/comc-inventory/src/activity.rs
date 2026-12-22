//! Observed sales turnover and configurable market-discovery activity rules.
use crate::InventoryError;
use serde::{Deserialize, Serialize};

const MAX_LOOKBACK_DAYS: u16 = 365;
const MAX_MINIMUM_SALES: u16 = 1_000;
const MAX_OBSERVED_SALES: u32 = 20_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct ActivitySettings {
    pub inactivity_days: u16,
    pub inactivity_cooldown_days: u16,
    pub no_sales_cooldown_days: u16,
    pub minimum_sales: u16,
    pub minimum_lookback_days: u16,
}

impl Default for ActivitySettings {
    fn default() -> Self {
        Self {
            inactivity_days: 7,
            inactivity_cooldown_days: 7,
            no_sales_cooldown_days: 7,
            minimum_sales: 0,
            minimum_lookback_days: 7,
        }
    }
}

impl ActivitySettings {
    pub fn validate(&self) -> Result<(), InventoryError> {
        if self.inactivity_days > MAX_LOOKBACK_DAYS
            || !(1..=MAX_LOOKBACK_DAYS).contains(&self.inactivity_cooldown_days)
            || self.no_sales_cooldown_days > MAX_LOOKBACK_DAYS
            || self.minimum_sales > MAX_MINIMUM_SALES
            || !(1..=MAX_LOOKBACK_DAYS).contains(&self.minimum_lookback_days)
        {
            return Err(InventoryError::Invalid(
                "Use activity periods of 1–365 days (zero disables a rule) and a minimum of up to 1,000 sales.",
            ));
        }
        Ok(())
    }

    pub fn assess(&self, activity: &SalesActivity) -> Option<ActivityReason> {
        if self.validate().is_err() || !activity.valid() {
            return None;
        }
        if activity.no_recorded_sales {
            // The owner can explicitly retain no-sales cards even when a minimum
            // volume rule is enabled for cards with a recorded sale history.
            return (self.no_sales_cooldown_days > 0).then_some(ActivityReason::NoRecordedSales);
        }
        let latest = calendar_day(activity.latest_sale_on.as_deref()?)?;
        let age = calendar_day(&activity.as_of)?.checked_sub(latest)?;
        if self.inactivity_days > 0 && age > u32::from(self.inactivity_days) {
            return Some(ActivityReason::Inactive);
        }
        if self.minimum_sales > 0
            && activity.counts.iter().any(|window| {
                window.days == self.minimum_lookback_days
                    && window.complete
                    && window.count < u32::from(self.minimum_sales)
            })
        {
            return Some(ActivityReason::LowVolume);
        }
        None
    }

    pub fn cooldown_days(&self, reason: ActivityReason) -> u16 {
        match reason {
            ActivityReason::NoRecordedSales => self.no_sales_cooldown_days,
            ActivityReason::Inactive | ActivityReason::LowVolume => self.inactivity_cooldown_days,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ActivityCount {
    pub days: u16,
    /// Number of observed completed transactions within this calendar-day window.
    pub count: u32,
    /// False means the count is a lower bound from the pages that were read.
    pub complete: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SalesActivity {
    pub as_of: String,
    pub latest_sale_on: Option<String>,
    pub no_recorded_sales: bool,
    pub counts: Vec<ActivityCount>,
}

impl SalesActivity {
    pub fn valid(&self) -> bool {
        let Some(as_of) = calendar_day(&self.as_of) else {
            return false;
        };
        let age = if let Some(date) = self.latest_sale_on.as_deref() {
            let Some(latest) = calendar_day(date) else {
                return false;
            };
            let Some(age) = as_of.checked_sub(latest) else {
                return false;
            };
            if self.no_recorded_sales {
                return false;
            }
            Some(age)
        } else {
            None
        };
        if self.counts.len() > 3 {
            return false;
        }
        for (index, window) in self.counts.iter().enumerate() {
            if !(1..=MAX_LOOKBACK_DAYS).contains(&window.days)
                || window.count > MAX_OBSERVED_SALES
                || self.counts[index + 1..]
                    .iter()
                    .any(|other| other.days == window.days)
            {
                return false;
            }
            if self.no_recorded_sales {
                if window.count != 0 || !window.complete {
                    return false;
                }
            } else if let Some(age) = age {
                if (age <= u32::from(window.days)) != (window.count > 0) {
                    return false;
                }
            } else if window.complete {
                // Unknown latest activity never proves a complete volume window.
                return false;
            }
            if self.counts.iter().any(|other| {
                other.days > window.days
                    && (other.count < window.count || other.complete && !window.complete)
            }) {
                return false;
            }
        }
        true
    }

    pub fn verified_latest(&self) -> bool {
        self.no_recorded_sales || self.latest_sale_on.is_some()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ActivityReason {
    Inactive,
    NoRecordedSales,
    LowVolume,
}

impl ActivityReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Inactive => "inactive",
            Self::NoRecordedSales => "noRecordedSales",
            Self::LowVolume => "lowVolume",
        }
    }

    pub fn from_saved(value: &str) -> Option<Self> {
        match value {
            "inactive" => Some(Self::Inactive),
            "noRecordedSales" => Some(Self::NoRecordedSales),
            "lowVolume" => Some(Self::LowVolume),
            _ => None,
        }
    }

    pub(crate) fn supported_by(self, activity: &SalesActivity) -> bool {
        match self {
            Self::NoRecordedSales => activity.no_recorded_sales,
            Self::Inactive => activity.latest_sale_on.is_some(),
            Self::LowVolume => {
                activity.latest_sale_on.is_some()
                    && activity.counts.iter().any(|window| window.complete)
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SalesActivityEvidence {
    pub evidence: SalesActivity,
    pub checked_at: String,
    pub deferral_reason: Option<ActivityReason>,
    pub recheck_at: Option<String>,
}

/// Validate a provider calendar date and convert to a monotonically increasing day number.
pub(crate) fn calendar_day(date: &str) -> Option<u32> {
    let [year, month, day] = date.split('-').collect::<Vec<_>>()[..] else {
        return None;
    };
    if [(year, 4), (month, 2), (day, 2)]
        .iter()
        .any(|(part, width)| {
            part.len() != *width || !part.bytes().all(|byte| byte.is_ascii_digit())
        })
    {
        return None;
    }
    let year = year.parse::<u32>().ok()?;
    let month = month.parse::<usize>().ok()?;
    let day = day.parse::<u32>().ok()?;
    if !(2000..=2100).contains(&year) || !(1..=12).contains(&month) {
        return None;
    }
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let months = [
        31u32,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    if !(1..=months[month - 1]).contains(&day) {
        return None;
    }
    let previous = year - 1;
    Some(
        previous * 365 + previous / 4 - previous / 100
            + previous / 400
            + months[..month - 1].iter().sum::<u32>()
            + day,
    )
}
