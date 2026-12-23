//! DNS checks for the setup screen and the admin panel: does the domain point here, are
//! the mail records (SPF, DKIM, DMARC, reverse DNS) in place.

use hickory_resolver::TokioResolver;
use serde::Serialize;
use std::net::IpAddr;

fn resolver() -> Result<TokioResolver, String> {
    let mut b = hickory_resolver::Resolver::builder_tokio().map_err(|e| e.to_string())?;
    // Fresh answers: the user is adding records right now.
    b.options_mut().cache_size = 0;
    Ok(b.build())
}

#[derive(Debug, Serialize)]
pub struct DomainCheck {
    pub domain: String,
    /// IPv4 addresses the name points to now.
    pub found: Vec<String>,
    /// This server's address.
    pub expected: String,
    pub ok: bool,
}

pub async fn check_domain(domain: &str, my_ip: IpAddr) -> DomainCheck {
    let found: Vec<String> = match resolver() {
        Ok(r) => match r.ipv4_lookup(format!("{domain}.")).await {
            Ok(l) => l.iter().map(|a| a.0.to_string()).collect(),
            Err(_) => vec![],
        },
        Err(_) => vec![],
    };
    let expected = my_ip.to_string();
    DomainCheck { domain: domain.into(), ok: found.contains(&expected), found, expected }
}

/// One record the user should add, with what is there now.
#[derive(Debug, Serialize)]
pub struct RecordCheck {
    pub kind: &'static str,
    pub label: String,
    /// The name to enter in the DNS panel ("@" style relative names are given too).
    pub name: String,
    pub value: String,
    /// "ok" | "missing" | "different"
    pub status: &'static str,
    pub found: Vec<String>,
    /// A deferred text (crate::i18n), rendered in the panel's language.
    pub help: String,
}

async fn txt(r: &TokioResolver, name: &str) -> Vec<String> {
    match r.txt_lookup(format!("{name}.")).await {
        Ok(l) => l
            .iter()
            .map(|t| t.txt_data().iter().map(|b| String::from_utf8_lossy(b).to_string()).collect::<String>())
            .collect(),
        Err(_) => vec![],
    }
}

/// The records that make mail from `mail_domain` (sent by this server) trusted.
pub async fn mail_records(mail_domain: &str, hostname: &str, my_ip: IpAddr, dkim_value: &str) -> Vec<RecordCheck> {
    let Ok(r) = resolver() else { return vec![] };
    let ip = my_ip.to_string();

    // SPF: one record per name; if one exists, ours must be merged into it.
    let spf_found: Vec<String> = txt(&r, mail_domain).await.into_iter().filter(|t| t.starts_with("v=spf1")).collect();
    let (spf_value, spf_status) = match spf_found.first() {
        None => (format!("v=spf1 ip4:{ip} ~all"), "missing"),
        Some(old) if old.contains(&format!("ip4:{ip}")) || old.split_whitespace().any(|w| w == "a" || w == "+a") => (old.clone(), "ok"),
        Some(old) => (old.replacen("v=spf1", &format!("v=spf1 ip4:{ip}"), 1), "different"),
    };

    let dkim_name = format!("{}._domainkey.{mail_domain}", crate::mail::DKIM_SELECTOR);
    let dkim_found = txt(&r, &dkim_name).await;
    let key_part = dkim_value.split("p=").nth(1).unwrap_or("");
    let dkim_status = if dkim_found.is_empty() {
        "missing"
    } else if dkim_found.iter().any(|t| t.replace(' ', "").contains(key_part)) {
        "ok"
    } else {
        "different"
    };

    let dmarc_name = format!("_dmarc.{mail_domain}");
    let dmarc_found: Vec<String> = txt(&r, &dmarc_name).await.into_iter().filter(|t| t.starts_with("v=DMARC1")).collect();

    let ptr_found: Vec<String> = match r.reverse_lookup(my_ip).await {
        Ok(l) => l.iter().map(|n| n.to_utf8().trim_end_matches('.').to_string()).collect(),
        Err(_) => vec![],
    };
    let ptr_status = if ptr_found.iter().any(|p| p.eq_ignore_ascii_case(hostname)) {
        "ok"
    } else if ptr_found.is_empty() {
        "missing"
    } else {
        "different"
    };

    vec![
        RecordCheck {
            kind: "TXT",
            label: "SPF".into(),
            name: mail_domain.into(),
            value: spf_value,
            status: spf_status,
            found: spf_found,
            help: tx!("dns.spf.help"),
        },
        RecordCheck {
            kind: "TXT",
            label: "DKIM".into(),
            name: dkim_name,
            value: dkim_value.into(),
            status: dkim_status,
            found: dkim_found,
            help: tx!("dns.dkim.help"),
        },
        RecordCheck {
            kind: "TXT",
            label: "DMARC".into(),
            name: dmarc_name,
            value: "v=DMARC1; p=none".into(),
            status: if dmarc_found.is_empty() { "missing" } else { "ok" },
            found: dmarc_found,
            help: tx!("dns.dmarc.help"),
        },
        RecordCheck {
            kind: "PTR",
            label: tx!("dns.ptr.label"),
            name: ip.clone(),
            value: hostname.into(),
            status: ptr_status,
            found: ptr_found,
            help: tx!("dns.ptr.help"),
        },
    ]
}
