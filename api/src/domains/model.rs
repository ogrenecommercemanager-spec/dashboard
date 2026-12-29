use super::Failure::{self, Conflict, Invalid};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

const CAP: i32 = 2000;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Command {
    pub hostname: String,
    pub action: String,
    pub approval: Option<String>,
    pub accepted_minor: Option<i32>,
    pub registrar: Option<String>,
}

// Synthetic provider observations. Never deserialize these from a merchant request.
#[derive(Deserialize, Default)]
#[serde(default)]
pub(super) struct Facts {
    pub day: i32,
    pub price: Option<i32>,
    pub renewal: Option<i32>,
    pub usd: bool,
    pub annual: bool,
    pub available: bool,
    pub bounded: bool,
    pub premium: bool,
    pub permission: String,
    pub payment_declined: bool,
    pub outcome: String,
    pub expiry: Option<i32>,
    pub debit: Option<i32>,
    pub cutoff: Option<i32>,
    pub auto: bool,
    pub synced: bool,
    pub txt: String,
    pub points_here: bool,
    pub tls: i32,
    pub https: bool,
    pub transfer: String,
    pub ack: bool,
}
#[derive(Serialize, Deserialize, Clone)]
pub(super) struct Quote {
    pub id: Uuid,
    pub day: i32,
    pub operation: String,
    pub price: i32,
    pub renewal: i32,
    pub premium: bool,
}
impl Quote {
    pub fn excess(&self) -> i32 {
        (self.price - CAP).max(0)
    }
}
#[derive(Serialize, Deserialize, Default)]
pub(super) struct Domain {
    pub quote: Option<Quote>,
    pub pending: bool,
    pub last: Option<Uuid>,
    pub registration: Option<Uuid>,
    pub managed: bool,
    pub paid_until: i32,
    pub challenge: String,
    #[serde(default)]
    proof_until: i32,
    pub verified: bool,
    pub routed: bool,
    pub tls: i32,
    pub status: String,
    pub transfer: String,
    pub registrar: String,
    pub transfer_request: Option<Uuid>,
    pub expiry: i32,
    pub debit: Option<i32>,
    pub cutoff: Option<i32>,
    pub synced: Option<i32>,
    pub renewal: i32,
    pub auto: bool,
    pub alerts: Vec<Alert>,
    pub ledger: Vec<serde_json::Value>,
}
#[derive(Serialize, Deserialize)]
pub(super) struct Alert {
    key: String,
    cycle: i32,
    day: i32,
    assigned: String,
    #[serde(default)]
    recipients: Vec<String>,
    acknowledged: bool,
    resolved: bool,
}
impl Domain {
    pub fn deadline(&self) -> i32 {
        [self.debit, self.cutoff, Some(self.expiry)]
            .into_iter()
            .flatten()
            .min()
            .unwrap_or(0)
    }
    fn alert(&mut self, reason: &str, day: i32) {
        if !self
            .alerts
            .iter()
            .any(|a| a.cycle == self.expiry && a.key == reason && !a.resolved)
        {
            self.alerts.push(Alert {
                key: reason.to_string(),
                cycle: self.expiry,
                day,
                assigned: "domain-operator".into(),
                recipients: vec!["OEM".into(), "owner".into()],
                acknowledged: false,
                resolved: false,
            })
        }
    }
    fn prices(&self, f: &Facts, renew: bool) -> Result<(i32, i32), Failure> {
        if !f.usd || !f.annual || !f.bounded || !f.available || !f.synced {
            return Err(Conflict);
        }
        let next = f.renewal.ok_or(Conflict)?;
        let price = if renew {
            next
        } else {
            f.price.ok_or(Conflict)?
        };
        if price < 0 || next < 0 {
            return Err(Conflict);
        }
        Ok((price, next))
    }
    fn settle(&mut self, f: &Facts, q: &Quote) {
        let excess = q.excess();
        match f.outcome.as_str() {
            "failed" => {
                if excess > 0 {
                    self.ledger
                        .push(serde_json::json!({"refund":excess,"quote":q.id}));
                }
                self.status = "refunded or voided".into();
                self.alert("purchase failed", f.day);
            }
            "confirmed" if f.expiry.is_some_and(|e| e > self.paid_until.max(f.day)) => {
                let id = *self.registration.get_or_insert_with(Uuid::new_v4);
                self.managed = true;
                self.expiry = f.expiry.unwrap();
                self.paid_until = self.expiry;
                self.renewal = q.renewal;
                self.synced = Some(f.day);
                self.debit = f.debit;
                self.cutoff = f.cutoff;
                self.auto = f.auto
                    && f.bounded
                    && q.renewal <= CAP
                    && !f.premium
                    && f.debit.is_some()
                    && f.cutoff.is_some();
                self.ledger.push(serde_json::json!({"registration":id,"quote":q.id,"receipt":Uuid::new_v4(),
                    "payer":"OEM","gross":q.price,"oem":q.price-excess,"business":excess,"paid_until":self.expiry}));
                for alert in &mut self.alerts {
                    alert.resolved = true
                }
                self.status = "confirmed".into();
            }
            _ => {
                self.pending = true;
                self.status = "reconciliation required".into();
                self.alert("unconfirmed registrar outcome", f.day);
                return;
            }
        }
        self.last = Some(q.id);
        self.pending = false;
        self.quote = None;
    }
    pub fn billing(
        &mut self,
        c: &Command,
        f: &Facts,
        allowance_taken: bool,
    ) -> Result<(), Failure> {
        let renew = matches!(c.action.as_str(), "renew" | "renew_quote");
        if c.action == "reconcile" {
            if !self.pending {
                return Err(Conflict);
            }
            self.settle(f, &self.quote.clone().ok_or(Conflict)?);
            return Ok(());
        }
        if self.pending
            || allowance_taken
            || self.managed != renew
            || !self.transfer.is_empty()
            || c.hostname.split('.').count() != 2
            || (!renew && (self.verified || self.registration.is_some()))
        {
            return Err(Conflict);
        }
        if renew && (self.paid_until - f.day > 90 || self.paid_until <= f.day) {
            return Err(Conflict);
        }
        let (price, renewal) = self.prices(f, renew)?;
        let operation = if renew { "renew" } else { "purchase" };
        if c.action.ends_with("quote") {
            self.quote = Some(Quote {
                id: Uuid::new_v4(),
                day: f.day,
                operation: operation.into(),
                price,
                renewal,
                premium: f.premium,
            });
            self.status = "quoted".into();
            return Ok(());
        }
        let q = self.quote.clone().ok_or(Conflict)?;
        if c.approval.as_deref() != Some(q.id.to_string().as_str())
            || q.operation != c.action
            || c.accepted_minor != Some(q.excess())
            || q.day != f.day
            || price != q.price
            || renewal != q.renewal
            || q.premium != f.premium
            || (q.premium && f.permission != q.id.to_string())
        {
            return Err(Conflict);
        }
        if q.excess() > 0 && f.payment_declined {
            self.status = "payment declined".into();
            self.alert("payment declined", f.day);
            self.quote = None;
            return Ok(());
        }
        self.ledger.push(
            serde_json::json!({"approved":q,"operator_approved":q.premium,"collected":q.excess()}),
        );
        self.settle(f, &q);
        Ok(())
    }

    fn sync(&mut self, f: &Facts) {
        // Registrar evidence must match the covered cycle. Never infer a
        // charge from a new date alone or replay a pending paid operation.
        if self.managed
            && self.auto
            && !self.pending
            && self.transfer.is_empty()
            && f.auto
            && !f.premium
            && f.outcome == "confirmed"
            && f.day >= self.deadline()
            && f.expiry.is_some_and(|e| e > self.paid_until && e > f.day)
        {
            if let Ok((price, renewal)) = self.prices(f, true) {
                if price <= CAP {
                    let quote = Quote {
                        id: Uuid::new_v4(),
                        operation: "auto-renew".into(),
                        price,
                        renewal,
                        premium: false,
                        day: f.day,
                    };
                    self.ledger
                        .push(serde_json::json!({"provider_confirmation":quote}));
                    self.settle(f, &quote);
                    return;
                }
            }
        }
        if f.synced {
            self.synced = Some(f.day);
            self.debit = f.debit;
            self.cutoff = f.cutoff;
            if !self.managed {
                self.expiry = f.expiry.unwrap_or(0)
            }
            self.renewal = f.renewal.unwrap_or(0);
            self.auto = self.managed
                && self.transfer.is_empty()
                && f.debit.is_some()
                && f.cutoff.is_some()
                && f.expiry.is_some()
                && f.auto
                && self.prices(f, true).is_ok()
                && self.renewal <= CAP
                && !f.premium;
        }
        if !f.synced {
            self.auto = false;
        }
        if self.transfer == "pending" || self.transfer == "failed" {
            match f.transfer.as_str() {
                "confirmed" => {
                    self.transfer = "complete".into();
                    self.status = "transferred".into();
                    self.managed = false;
                    self.auto = false;
                    self.disconnect();
                    self.quote = None;
                    for a in &mut self.alerts {
                        a.resolved = true
                    }
                    return;
                }
                "failed" => {
                    self.transfer = "failed".into();
                    self.alert("transfer failed", f.day)
                }
                _ => {}
            }
        }
        if self.transfer == "complete" {
            return;
        }
        if f.synced {
            for item in &mut self.alerts {
                if item.key == "stale sync" {
                    item.resolved = true
                }
            }
        }
        if !f.synced || self.synced.is_none_or(|last| f.day - last > 1) {
            self.alert("stale sync", f.day)
        }
        if f.expiry.is_none()
            || self.expiry == 0
            || (self.managed && (self.debit.is_none() || self.cutoff.is_none()))
        {
            self.alert("verify dates manually", f.day)
        }
        if self.managed {
            if f.payment_declined {
                self.alert("payment declined", f.day)
            }
            if self.expiry <= f.day {
                self.alert("registration expired", f.day)
            }
            if !self.auto {
                self.alert("controlled renewal required", f.day)
            }
            if self.renewal > CAP {
                self.alert("owner consent required", f.day)
            }
        }
        if self.expiry > 0 {
            let remaining = self.deadline() - f.day;
            for threshold in [60, 30, 14, 7] {
                if remaining <= threshold {
                    self.alert(&format!("renewal {threshold} days"), f.day)
                }
            }
        }
        if f.ack {
            for a in &mut self.alerts {
                a.acknowledged = true
            }
        }
    }
    pub fn disconnect(&mut self) {
        self.challenge.clear();
        self.verified = false;
        self.routed = false;
        self.tls = 0;
    }
    pub fn change(&mut self, c: &Command, f: &Facts, allowance_taken: bool) -> Result<(), Failure> {
        match c.action.as_str() {
            "quote" | "renew_quote" | "purchase" | "renew" | "reconcile" => {
                self.billing(c, f, allowance_taken)?
            }
            "connect" => {
                if self.routed || self.pending {
                    return Err(Conflict);
                }
                self.disconnect();
                self.quote = None;
                self.challenge = Uuid::new_v4().to_string();
                self.proof_until = f.day + 1;
                self.status = "waiting for DNS".into();
            }
            "verify" | "sync" => {
                if c.action == "sync"
                    || (c.action == "verify"
                        && !self.managed
                        && c.hostname.matches('.').count() == 1
                        && f.txt == self.challenge
                        && !self.challenge.is_empty())
                {
                    self.sync(f)
                }
                if !self.challenge.is_empty() {
                    let proof =
                        f.txt == self.challenge && (self.verified || f.day <= self.proof_until);
                    self.verified = proof && f.points_here;
                    self.tls = if self.verified { f.tls } else { 0 };
                    if !self.healthy(f.day) || !f.https {
                        self.routed = false;
                        self.status = "verification or HTTPS required".into();
                        if self.tls <= f.day {
                            self.alert("certificate unavailable", f.day)
                        }
                    } else {
                        self.status = if self.routed { "active" } else { "verified" }.into()
                    }
                }
            }
            "activate" | "alias" => {
                if !self.healthy(f.day)
                    || !f.https
                    || !f.points_here
                    || f.tls <= f.day
                    || f.txt != self.challenge
                {
                    return Err(Conflict);
                }
                self.routed = true;
                self.status = "active".into();
            }
            "disconnect" => {
                self.disconnect();
                if !self.managed {
                    self.expiry = 0;
                    self.debit = None;
                    self.cutoff = None;
                }
                self.status = "disconnected".into()
            }
            "transfer" => {
                if !self.managed || self.pending || !self.transfer.is_empty() {
                    return Err(Conflict);
                }
                let registrar = c.registrar.as_deref().ok_or(Invalid)?;
                if !matches!(registrar, "Test North" | "Test South") {
                    return Err(Invalid);
                }
                self.registrar = registrar.into();
                self.transfer_request = Some(Uuid::new_v4());
                self.transfer = "pending".into();
                self.auto = false;
            }
            _ => return Err(Invalid),
        }
        Ok(())
    }
    pub fn healthy(&self, day: i32) -> bool {
        self.verified && self.tls > day && (self.expiry == 0 || self.expiry > day)
    }
}
