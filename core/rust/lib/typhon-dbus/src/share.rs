//! `io.typhon.Share1`, the ShareByHand daemon on the session bus.

#[zbus::proxy(
    interface = "io.typhon.Share1",
    default_service = "io.typhon.Share1",
    default_path = "/io/typhon/Share1"
)]
pub trait Share {
    /// `camera` or `ready`.
    fn share(&self, items: &[String]) -> zbus::Result<String>;
    fn share_text(&self, text: &str) -> zbus::Result<String>;
    fn list_devices(&self) -> zbus::Result<Vec<(String, String, u64)>>;
}
