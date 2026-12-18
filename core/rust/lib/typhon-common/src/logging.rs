use tracing_subscriber::{fmt, EnvFilter};

/// Initialize tracing for a Typhon service
pub fn init(service: &str) {
    let env_filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("info"))
        .add_directive("typhon=debug".parse().unwrap());

    fmt()
        .with_env_filter(env_filter)
        .with_target(true)
        .with_thread_ids(true)
        .init();

    tracing::info!("Typhon {} initialized", service);
}
