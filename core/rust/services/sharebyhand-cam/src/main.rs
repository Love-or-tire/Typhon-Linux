//! `sharebyhand-cam [--watch] sending|waiting_receive [seconds]`: runs only while a share waits,
//! reports gestures to the daemon on loopback, and exits. `--watch` prints them instead.

mod camera;
mod gesture;
mod hand;

use gesture::{classify, Mode, Watch};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

const DAEMON: &str = "127.0.0.1:5890";

fn post(event: &str) {
    let send = || -> std::io::Result<()> {
        let mut stream = TcpStream::connect(DAEMON)?;
        stream.set_read_timeout(Some(Duration::from_millis(1500)))?;
        write!(
            stream,
            "POST /api/cam-event?ev={event} HTTP/1.1\r\nHost: {DAEMON}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        )?;
        stream.read_exact(&mut [0; 12])
    };
    // Nobody to tell when the daemon is gone.
    let _ = send();
}

fn model() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("SHAREBYHAND_MODEL") {
        return Some(path.into());
    }
    let name = "typhon/airdrop-byhand/hand_landmarker.task";
    let home = std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share").join(name));
    home.into_iter()
        .chain([PathBuf::from("/usr/share").join(name)])
        .find(|p| p.is_file())
}

fn watch(mode: Mode, time: Duration, report: &dyn Fn(&str)) -> anyhow::Result<()> {
    let path = model().ok_or_else(|| anyhow::anyhow!("hand_landmarker.task is not installed"))?;
    let mut tracker = hand::Tracker::open(&path)?;
    let mut camera = camera::Camera::first().ok_or_else(|| anyhow::anyhow!("no usable camera"))?;
    let mut gestures = Watch::new(mode);
    let end = Instant::now() + time;
    let mut bad_frames = 0;
    while Instant::now() < end {
        let image = match camera.frame() {
            Ok(image) => image,
            Err(e) => {
                bad_frames += 1;
                if bad_frames > 150 {
                    return Err(e);
                }
                std::thread::sleep(Duration::from_millis(30));
                continue;
            }
        };
        bad_frames = 0;
        let seen = tracker.joints(&image)?.map(|joints| classify(&joints));
        if let Some((event, done)) = gestures.see(seen, Instant::now()) {
            report(event);
            if done {
                break;
            }
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let testing = args.first().is_some_and(|a| a == "--watch");
    if testing {
        args.remove(0);
    }
    let mode = match args.first().map(String::as_str) {
        None | Some("sending") => Mode::Sending,
        Some("waiting_receive") => Mode::Receiving,
        Some(other) => {
            eprintln!("sharebyhand-cam: unknown mode {other:?}");
            post("off");
            return ExitCode::from(2);
        }
    };
    let seconds: f64 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(30.0);
    let time = Duration::from_secs_f64(seconds.clamp(5.0, 120.0));

    let report: &dyn Fn(&str) = if testing {
        &|event| println!("{event}")
    } else {
        &|event| post(event)
    };
    // A camera that stops answering blocks the read, so the limit is enforced from outside too.
    std::thread::spawn(move || {
        std::thread::sleep(time + Duration::from_secs(10));
        if !testing {
            post("off");
        }
        std::process::exit(1);
    });
    let result = watch(mode, time, report);
    // The daemon's island keeps showing "camera on" until it hears this.
    if !testing {
        post("off");
    }
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("sharebyhand-cam: {e:#}");
            ExitCode::FAILURE
        }
    }
}
