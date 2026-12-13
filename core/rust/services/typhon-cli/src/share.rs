//! `typhon share`: the client of the ShareByHand menu entries.

use std::collections::HashMap;
use std::path::Path;
use typhon_common::{Result, TyphonError};
use typhon_dbus::ShareProxy;
use zbus::zvariant::Value;

/// Links and URIs stay as they are; paths become absolute, since the daemon has its own
/// working directory.
fn absolute(item: String, cwd: &Path) -> String {
    if item.contains("://") {
        item
    } else {
        cwd.join(item).to_string_lossy().into_owned()
    }
}

fn outcome(answer: &str, paired: bool) -> String {
    let mut text = match answer {
        "camera" => "Camera đang chờ: xòe tay rồi nắm lại để gửi.",
        _ => "Đã sẵn sàng, mở ShareByHand trên điện thoại để nhận.",
    }
    .to_owned();
    if !paired {
        text.push_str(" Chưa có điện thoại nào được ghép đôi.");
    }
    text
}

async fn send(items: Vec<String>, text: Option<String>) -> zbus::Result<String> {
    let bus = zbus::Connection::session().await?;
    let share = ShareProxy::new(&bus).await?;
    let answer = match text {
        Some(text) => share.share_text(&text).await?,
        None => share.share(&items).await?,
    };
    let paired = !share.list_devices().await?.is_empty();
    Ok(outcome(&answer, paired))
}

async fn show(message: &str) -> zbus::Result<()> {
    let bus = zbus::Connection::session().await?;
    let hints: HashMap<&str, Value<'_>> = HashMap::new();
    bus.call_method(
        Some("org.freedesktop.Notifications"),
        "/org/freedesktop/Notifications",
        Some("org.freedesktop.Notifications"),
        "Notify",
        &(
            "ShareByHand",
            0u32,
            "typhon-logo",
            "ShareByHand",
            message,
            Vec::<&str>::new(),
            hints,
            -1i32,
        ),
    )
    .await
    .map(drop)
}

pub async fn run(items: Vec<String>, text: Option<String>, notify: bool) -> Result<()> {
    let cwd = std::env::current_dir()?;
    let items = items.into_iter().map(|i| absolute(i, &cwd)).collect();
    let result = send(items, text).await;
    let message = match &result {
        Ok(message) => message.clone(),
        Err(e) => format!("Không chia sẻ được: {e}"),
    };
    if notify {
        // The share itself already happened or failed; a missing notification server changes nothing.
        let _ = show(&message).await;
    }
    match result {
        Ok(_) => {
            println!("{message}");
            Ok(())
        }
        Err(e) => Err(TyphonError::package(e.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_become_absolute_and_links_stay() {
        let cwd = Path::new("/home/a");
        assert_eq!(absolute("b c.txt".into(), cwd), "/home/a/b c.txt");
        assert_eq!(absolute("/x".into(), cwd), "/x");
        assert_eq!(absolute("https://e.org/".into(), cwd), "https://e.org/");
        assert!(outcome("camera", false).contains("Chưa có điện thoại"));
    }
}
