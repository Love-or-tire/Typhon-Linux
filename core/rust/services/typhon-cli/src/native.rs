//! The Chrome extension's native messaging host: one length-prefixed JSON message in, one out.

use crate::share::{self, Target};
use std::io::{self, Read, Write};

/// Chrome passes the calling extension's origin as the first argument.
pub const ORIGIN_PREFIX: &str = "chrome-extension://";

#[derive(Debug, PartialEq)]
pub enum Request {
    Link(String),
    Text(String),
}

/// Only a web link or a piece of text is accepted; a web page must never name a local file.
pub fn parse(message: &[u8]) -> Option<Request> {
    let json: serde_json::Value = serde_json::from_slice(message).ok()?;
    if let Some(url) = json["url"].as_str() {
        return (url.starts_with("https://") || url.starts_with("http://"))
            .then(|| Request::Link(url.to_owned()));
    }
    let text = json["text"].as_str()?;
    (!text.trim().is_empty()).then(|| Request::Text(text.to_owned()))
}

fn read_message(input: &mut impl Read) -> io::Result<Vec<u8>> {
    let mut length = [0u8; 4];
    input.read_exact(&mut length)?;
    let length = u32::from_ne_bytes(length) as usize;
    if length > 1 << 20 {
        return Err(io::Error::other("message too long"));
    }
    let mut message = vec![0; length];
    input.read_exact(&mut message)?;
    Ok(message)
}

fn write_message(output: &mut impl Write, ok: bool) -> io::Result<()> {
    let body = format!("{{\"ok\":{ok}}}");
    output.write_all(&(body.len() as u32).to_ne_bytes())?;
    output.write_all(body.as_bytes())?;
    output.flush()
}

pub async fn run() -> anyhow::Result<()> {
    let request = parse(&read_message(&mut io::stdin().lock())?);
    let ok = match request {
        // `--text` turns a bare link into a link, so both go the right way.
        Some(Request::Link(url)) => share::run(vec![url], None, Target::Ask, true).await.is_ok(),
        Some(Request::Text(text)) => share::run(Vec::new(), Some(text), Target::Ask, true)
            .await
            .is_ok(),
        None => false,
    };
    write_message(&mut io::stdout().lock(), ok)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_links_and_text_but_never_files() {
        assert_eq!(
            parse(br#"{"url":"https://e.org"}"#),
            Some(Request::Link("https://e.org".into()))
        );
        assert_eq!(parse(br#"{"text":"a"}"#), Some(Request::Text("a".into())));
        for bad in [
            r#"{"url":"file:///etc/passwd"}"#,
            r#"{"url":"/etc/passwd"}"#,
            r#"{"text":" "}"#,
            "{}",
        ] {
            assert_eq!(parse(bad.as_bytes()), None, "{bad}");
        }
        let mut framed = 2u32.to_ne_bytes().to_vec();
        framed.extend(b"{}");
        assert_eq!(read_message(&mut framed.as_slice()).unwrap(), b"{}");
    }
}
