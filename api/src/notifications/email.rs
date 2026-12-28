//! Plain-text mail to a disposable SMTP capture service on loopback only.
use super::{repository, Adapter, Job, Outcome, PgPool, Uuid};
use base64::{engine::general_purpose::STANDARD, Engine};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::TcpStream,
};

pub(crate) fn local_address(address: &str) -> bool {
    let Some((user, domain)) = address.split_once('@') else {
        return false;
    };
    address.len() <= 254
        && (1..=64).contains(&user.len())
        && !user.starts_with('.')
        && !user.ends_with('.')
        && !user.contains("..")
        && user
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._+-".contains(&b))
        && domain.ends_with(".test")
        && domain.split('.').all(|part| {
            (1..=63).contains(&part.len())
                && !part.starts_with('-')
                && !part.ends_with('-')
                && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

#[derive(sqlx::FromRow)]
pub(super) struct Mail {
    order_id: Option<Uuid>,
    kind: String,
    store: String,
    pickup: String,
    recipient: String,
    address: String,
    tracking: Option<String>,
    amount_minor: Option<i32>,
    name: Option<String>,
    available: Option<i64>,
}
impl Mail {
    fn render(&self, id: Uuid) -> Option<String> {
        if !local_address(&self.address) {
            return None;
        }
        let money = || {
            let cents = self.amount_minor?.unsigned_abs();
            Some(format!("USD {}.{:02}", cents / 100, cents % 100))
        };
        let (subject, detail) = match (self.recipient.as_str(), self.kind.as_str()) {
            ("buyer", "paid") => (
                "Order confirmed",
                format!("Thank you. We received your payment of {}.", money()?),
            ),
            ("buyer", "refunded") => (
                "Refund issued",
                format!("We issued a refund of {}.", money()?),
            ),
            ("buyer", "canceled") => ("Order canceled", "Your order has been canceled.".into()),
            ("buyer", "shipped") => (
                "Order shipped",
                format!("Tracking number: {}", self.tracking.as_ref()?),
            ),
            ("buyer", "ready_for_pickup") => ("Ready for pickup", self.pickup.clone()),
            ("buyer", "picked_up") => ("Pickup complete", "Your order has been picked up.".into()),
            ("store", "paid") => (
                "New paid order",
                format!("Payment received for {}.", money()?),
            ),
            ("store", "low_stock") => (
                "Low stock",
                format!(
                    "{} has {} units available.",
                    self.name.as_ref()?,
                    self.available?
                ),
            ),
            ("store", "overdue") => (
                "Fulfillment overdue",
                "Please check this unfulfilled order.".into(),
            ),
            _ => return None,
        };
        let order = self
            .order_id
            .map(|o| format!("Order {o}\r\n"))
            .unwrap_or_default();
        let body = STANDARD.encode(format!("{}\r\n{order}{detail}\r\n", self.store));
        let wrapped = body
            .as_bytes()
            .chunks(76)
            .map(|line| std::str::from_utf8(line).unwrap())
            .collect::<Vec<_>>()
            .join("\r\n");
        Some(format!("From: orders@oem.test\r\nTo: {}\r\nSubject: {subject}\r\nMessage-ID: <{id}@oem.test>\r\nMIME-Version: 1.0\r\nContent-Type: text/plain; charset=UTF-8\r\nContent-Transfer-Encoding: base64\r\n\r\n{wrapped}\r\n.\r\n",self.address))
    }
}

pub(super) struct Smtp<'a> {
    pub pool: &'a PgPool,
    pub port: u16,
}
impl Adapter for Smtp<'_> {
    fn channel(&self) -> &str {
        "email"
    }
    fn honors_key(&self, _: &str) -> bool {
        false
    }
    async fn send(&self, j: &Job) -> Outcome {
        let mail = match repository::mail(self.pool, j).await {
            Ok(Some(m)) => m,
            Ok(None) => return Outcome::Permanent,
            Err(_) => return Outcome::Transient,
        };
        let Some(data) = mail.render(j.id) else {
            return Outcome::Permanent;
        };
        let Ok(socket) = TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, self.port)).await
        else {
            return Outcome::Transient;
        };
        let mut io = BufReader::new(socket);
        let rcpt = format!("RCPT TO:<{}>\r\n", mail.address);
        for (line, want) in [
            ("", 220),
            ("HELO oem.test\r\n", 250),
            ("MAIL FROM:<orders@oem.test>\r\n", 250),
            (&rcpt, 250),
            ("DATA\r\n", 354),
            (&data, 250),
        ] {
            let uncertain = want == 250 && line == data;
            let failure = if uncertain {
                Outcome::Unknown
            } else {
                Outcome::Transient
            };
            if io.write_all(line.as_bytes()).await.is_err() {
                return failure;
            }
            loop {
                let mut response = String::new();
                if io.read_line(&mut response).await.is_err() {
                    return failure;
                }
                match response.get(..3).and_then(|v| v.parse::<u16>().ok()) {
                    Some(code) if code == want && response.as_bytes().get(3) == Some(&b'-') => {
                        continue
                    }
                    Some(code) if code == want => break,
                    Some(400..=499) => return Outcome::Transient,
                    Some(500..=599) => return Outcome::Permanent,
                    _ => return failure,
                }
            }
        }
        Outcome::Accepted
    }
}
