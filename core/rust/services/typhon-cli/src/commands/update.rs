use typhon_common::{Result, TyphonError};

pub async fn run() -> Result<()> {
    Err(TyphonError::package(
        "`typhon update` is not implemented yet",
    ))
}
