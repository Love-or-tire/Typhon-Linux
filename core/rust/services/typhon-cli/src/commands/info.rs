use typhon_common::{Result, TyphonError};

pub async fn run(_package: String) -> Result<()> {
    Err(TyphonError::package("`typhon info` is not implemented yet"))
}
