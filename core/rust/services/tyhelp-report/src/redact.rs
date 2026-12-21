//! Strips what identifies the user or the machine from log text.

use std::net::{Ipv4Addr, Ipv6Addr};

fn is_mac(token: &str) -> bool {
    let parts: Vec<&str> = token.split(':').collect();
    parts.len() == 6
        && parts
            .iter()
            .all(|p| p.len() == 2 && p.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Replaces addresses inside one word, keeping the punctuation around them.
fn redact_addresses(word: &str) -> String {
    word.split_inclusive(|c: char| !(c.is_ascii_hexdigit() || c == ':' || c == '.'))
        .map(|piece| {
            let end = piece
                .find(|c: char| !(c.is_ascii_hexdigit() || c == ':' || c == '.'))
                .unwrap_or(piece.len());
            let (token, rest) = piece.split_at(end);
            let core = token.trim_end_matches(['.', ':']);
            let tail = &token[core.len()..];
            // "10.0.0.2:443" is an address followed by a port.
            let host = core.split_once(':').map_or(core, |(host, _)| host);
            let label = if is_mac(core) {
                "<mac>".to_string()
            } else if core.parse::<Ipv6Addr>().is_ok() {
                "<ip>".to_string()
            } else if host.parse::<Ipv4Addr>().is_ok() {
                format!("<ip>{}", &core[host.len()..])
            } else {
                core.to_string()
            };
            format!("{label}{tail}{rest}")
        })
        .collect()
}

fn redact_emails(word: &str) -> &str {
    match word.split_once('@') {
        Some((name, domain)) if !name.is_empty() && domain.contains('.') => "<email>",
        _ => word,
    }
}

pub fn redact(text: &str, secrets: &[&str]) -> String {
    let mut text = text.to_string();
    for secret in secrets.iter().filter(|s| s.len() > 1) {
        text = text.replace(secret, "<private>");
    }
    text.split_inclusive(char::is_whitespace)
        .map(|chunk| {
            let word = chunk.trim_end_matches(char::is_whitespace);
            let space = &chunk[word.len()..];
            format!("{}{space}", redact_addresses(redact_emails(word)))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::redact;

    #[test]
    fn removes_names_addresses_and_mail() {
        let log =
            "sshd for alice from 192.168.1.7:22 (aa:bb:cc:dd:ee:ff) fe80::1 a.b@c.vn /home/alice/x\n";
        assert_eq!(
            redact(log, &["alice"]),
            "sshd for <private> from <ip>:22 (<mac>) <ip> <email> /home/<private>/x\n"
        );
    }

    #[test]
    fn keeps_ordinary_numbers() {
        let log = "kernel 7.0.0-48 error at 12:30:05: code 0x1f.\n";
        assert_eq!(redact(log, &[]), log);
    }
}
