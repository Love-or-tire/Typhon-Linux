//! What the user picked with "ShareByHand" in a menu, and how it is offered to the phone.

use std::path::PathBuf;

/// What goes to the phone: the protocol knows files and links.
#[derive(Clone, Debug, PartialEq)]
pub enum Payload {
    Url(String),
    Files(Vec<PathBuf>),
}

/// One link, or one or more regular files given as absolute paths or `file://` URIs.
pub fn payload(items: &[String], decode: fn(&str) -> String) -> Result<Payload, String> {
    if let [one] = items {
        if crate::is_http_url(one) {
            return Ok(Payload::Url(one.clone()));
        }
    }
    let files = items
        .iter()
        .map(|item| {
            let path = PathBuf::from(match item.strip_prefix("file://") {
                Some(rest) => decode(rest),
                None => item.clone(),
            });
            if path.is_absolute() && path.is_file() {
                Ok(path)
            } else {
                Err(format!("not a file: {item}"))
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    if files.is_empty() {
        Err("nothing to share".into())
    } else {
        Ok(Payload::Files(files))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_a_link_or_existing_files() {
        let plain = |s: &str| s.replace("%20", " ");
        let file = std::env::temp_dir().join(format!("share by hand {}", std::process::id()));
        std::fs::write(&file, "x").unwrap();
        let url = "https://example.org/a?b=1".to_string();
        assert_eq!(
            payload(std::slice::from_ref(&url), plain),
            Ok(Payload::Url(url.clone()))
        );
        let uri = format!("file://{}", file.display()).replace(' ', "%20");
        assert_eq!(
            payload(&[uri], plain),
            Ok(Payload::Files(vec![file.clone()]))
        );
        for bad in [
            vec![],
            vec!["relative".into()],
            vec!["/".into()],
            vec![url, "/etc/hostname".into()],
        ] {
            assert!(payload(&bad, plain).is_err(), "{bad:?}");
        }
        std::fs::remove_file(file).unwrap();
    }
}
