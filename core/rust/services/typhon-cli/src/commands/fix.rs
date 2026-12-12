use typhon_common::{Result, TyphonError};

pub async fn run(_action: String) -> Result<()> {
    Err(TyphonError::package("`typhon fix` is not implemented yet"))
}
