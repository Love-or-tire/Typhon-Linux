use typhon_common::{Result, TyphonError};

pub async fn run() -> Result<()> {
    Err(TyphonError::package(
        "`typhon doctor` is not implemented yet",
    ))
}
