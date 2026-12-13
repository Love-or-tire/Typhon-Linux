pub mod doctor;
pub mod fix;
pub mod info;
pub mod install;
pub mod list;
pub mod remove;
pub mod run_cmd;
pub mod search;
pub mod update;

/// Keeps a terminal opened from a menu entry on screen until Enter.
pub fn pause(wait: bool) {
    if wait {
        println!("\nNhấn Enter để đóng.");
        let _ = std::io::stdin().read_line(&mut String::new());
    }
}
