use typhon_common::{Result, TyphonError};

pub async fn run(_query: String) -> Result<()> {
    Err(TyphonError::package(
        "`typhon search` is not implemented yet",
    ))
}
