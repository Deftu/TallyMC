use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use serde::Deserialize;

use crate::store::IncomeRow;

pub const SOURCE: &str = "kofi";

/// Ko-fi's "Send test" button always uses this message ID.
const TEST_MESSAGE_ID: &str = "00000000-1111-2222-3333-444444444444";

/// The JSON Ko-fi posts in the `data` form field of every webhook call.
#[derive(Deserialize)]
pub struct Payload {
    pub verification_token: String,
    message_id: String,
    timestamp: DateTime<Utc>,
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    is_public: bool,
    from_name: Option<String>,
    message: Option<String>,
    amount: String,
    pub currency: String,
    #[serde(default)]
    is_subscription_payment: bool,
    kofi_transaction_id: Option<String>,
    tier_name: Option<String>,
}

impl Payload {
    pub fn is_test(&self) -> bool {
        self.message_id == TEST_MESSAGE_ID
    }

    /// The supporter's email and shipping details are never kept, and their name and message only
    /// when they chose to show them publicly.
    pub fn into_row(self) -> Result<IncomeRow> {
        let amount: f64 = self
            .amount
            .trim()
            .parse()
            .with_context(|| format!("amount \"{}\" isn't a number", self.amount))?;
        let public = |v: Option<String>| v.filter(|s| self.is_public && !s.trim().is_empty());
        Ok(IncomeRow {
            external_id: self
                .kofi_transaction_id
                .filter(|id| !id.is_empty())
                .unwrap_or(self.message_id),
            received_at: self.timestamp,
            amount,
            currency: self.currency.to_uppercase(),
            kind: self.kind.to_lowercase().replace(' ', "_"),
            recurring: self.is_subscription_payment,
            supporter: public(self.from_name),
            message: public(self.message),
            tier: self.tier_name,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hides_private_supporters() {
        let raw = r#"{
            "verification_token": "t", "message_id": "m1", "timestamp": "2026-02-01T10:00:00Z",
            "type": "Shop Order", "is_public": false, "from_name": "Jo", "message": "hi",
            "amount": "3.50", "email": "jo@example.com", "currency": "usd",
            "is_subscription_payment": false, "kofi_transaction_id": "tx1", "tier_name": null
        }"#;
        let row = serde_json::from_str::<Payload>(raw).unwrap().into_row().unwrap();
        assert_eq!(row.external_id, "tx1");
        assert_eq!(row.amount, 3.5);
        assert_eq!(row.kind, "shop_order");
        assert_eq!(row.currency, "USD");
        assert_eq!(row.supporter, None);
        assert_eq!(row.message, None);
    }
}
