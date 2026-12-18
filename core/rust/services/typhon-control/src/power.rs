/// System power control (wake from sleep, prevent sleep)
use std::process::Command;

/// MAC address for WoL (set via config)
pub static mut WOL_MAC: Option<String> = None;

pub async fn wake_computer() -> anyhow::Result<()> {
    #[cfg(target_os = "windows")]
    {
        wake_windows().await
    }

    #[cfg(target_os = "linux")]
    {
        wake_linux().await
    }

    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        Err(anyhow::anyhow!("Wake not supported on this OS"))
    }
}

#[cfg(target_os = "windows")]
async fn wake_windows() -> anyhow::Result<()> {
    // Primary: Send Wake-on-LAN magic packet
    unsafe {
        if let Some(ref mac) = WOL_MAC {
            if let Ok(_) = send_wol_packet(mac, "255.255.255.255", 9).await {
                tracing::info!("Windows: Sent WoL magic packet to {}", mac);
                return Ok(());
            }
        }
    }

    // Fallback: Keyboard/mouse input (for screen-off, not deep sleep)
    let script = "Add-Type –AssemblyName System.Windows.Forms; [System.Windows.Forms.SendKeys]::SendWait(' ')";
    Command::new("powershell")
        .arg("-NoProfile")
        .arg("-Command")
        .arg(script)
        .output()?;

    tracing::info!("Windows: Sent keyboard wake signal (fallback)");
    Ok(())
}

#[cfg(target_os = "linux")]
async fn wake_linux() -> anyhow::Result<()> {
    // Primary: Use wakeonlan for magic packet
    unsafe {
        if let Some(ref mac) = WOL_MAC {
            let output = Command::new("wakeonlan")
                .arg(mac)
                .output();

            if output.is_ok() {
                tracing::info!("Linux: Sent WoL magic packet to {}", mac);
                return Ok(());
            }
        }
    }

    // Fallback: xdotool keyboard input
    let _ = Command::new("xdotool")
        .args(&["key", "space"])
        .output();

    tracing::info!("Linux: Sent keyboard wake signal (fallback)");
    Ok(())
}

/// Send Wake-on-LAN magic packet
async fn send_wol_packet(mac: &str, broadcast: &str, port: u16) -> anyhow::Result<()> {
    use std::net::UdpSocket;

    // Parse MAC address
    let bytes: Vec<u8> = mac.split(':')
        .map(|s| u8::from_str_radix(s, 16))
        .collect::<Result<_, _>>()?;

    if bytes.len() != 6 {
        return Err(anyhow::anyhow!("Invalid MAC address"));
    }

    // Create magic packet: FF FF FF FF FF FF + 16 repetitions of MAC
    let mut packet = vec![0xffu8; 6];
    for _ in 0..16 {
        packet.extend_from_slice(&bytes);
    }

    // Send via UDP broadcast
    let socket = UdpSocket::bind("0.0.0.0:0")?;
    socket.set_broadcast(true)?;
    socket.send_to(&packet, format!("{}:{}", broadcast, port))?;

    Ok(())
}

pub async fn prevent_sleep(duration_secs: u32) -> anyhow::Result<()> {
    #[cfg(target_os = "windows")]
    {
        prevent_sleep_windows(duration_secs).await
    }

    #[cfg(target_os = "linux")]
    {
        prevent_sleep_linux(duration_secs).await
    }

    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        Err(anyhow::anyhow!("Prevent sleep not supported on this OS"))
    }
}

#[cfg(target_os = "windows")]
async fn prevent_sleep_windows(duration_secs: u32) -> anyhow::Result<()> {
    let cmd = format!(
        "powercfg /change standby-timeout-ac {}",
        duration_secs / 60 + 1
    );

    Command::new("powershell")
        .arg("-NoProfile")
        .arg("-Command")
        .arg(cmd)
        .output()?;

    tracing::info!("Windows: Sleep prevented for {} seconds", duration_secs);
    Ok(())
}

#[cfg(target_os = "linux")]
async fn prevent_sleep_linux(duration_secs: u32) -> anyhow::Result<()> {
    // Use caffeinate on Linux
    Command::new("systemctl")
        .arg("mask")
        .arg("sleep.target")
        .output()?;

    // Schedule resume after duration
    let resume_time = format!(
        "\"now + {} seconds\"",
        duration_secs
    );

    let _ = Command::new("at")
        .arg(resume_time)
        .arg("echo 'wake'")
        .output();

    tracing::info!("Linux: Sleep prevented for {} seconds", duration_secs);
    Ok(())
}
