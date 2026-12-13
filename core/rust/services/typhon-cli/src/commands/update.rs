use crate::client;
use std::io::{self, BufRead, Write};
use typhon_common::Result;

/// Anything but a clear yes keeps the system as it is.
fn said_yes(answer: &str) -> bool {
    matches!(
        answer.trim().to_lowercase().as_str(),
        "y" | "yes" | "c" | "co" | "có"
    )
}

pub async fn run(check: bool, yes: bool) -> Result<()> {
    let proxy = client::packages().await?;
    println!("Đang kiểm tra bản cập nhật…");
    let updates = proxy.list_updates().await.map_err(client::failed)?;
    if updates.is_empty() {
        println!("Mọi thứ đã mới nhất.");
        return Ok(());
    }
    for package in &updates {
        println!("{}", client::line(package));
    }
    println!("{} gói có bản mới.", updates.len());
    if check {
        return Ok(());
    }
    if !yes {
        print!("Cập nhật tất cả? [y/N] ");
        io::stdout().flush()?;
        let mut answer = String::new();
        io::stdin().lock().read_line(&mut answer)?;
        if !said_yes(&answer) {
            println!("Chưa cập nhật gì.");
            return Ok(());
        }
    }
    proxy.update_all().await.map_err(client::failed)?;
    println!("Đã cập nhật.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_clear_yes_updates() {
        for yes in ["y\n", " YES ", "Có"] {
            assert!(said_yes(yes), "{yes}");
        }
        for no in ["", "\n", "n", "yeah no", "k"] {
            assert!(!said_yes(no), "{no}");
        }
    }
}
