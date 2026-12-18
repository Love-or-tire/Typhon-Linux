use typhon_common::{Result, TyphonError};

pub async fn run(_package: String) -> Result<()> {
    Err(TyphonError::package(
        "`typhon remove` is not implemented yet",
    ))
}
