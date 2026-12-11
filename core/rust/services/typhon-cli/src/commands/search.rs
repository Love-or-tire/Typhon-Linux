use typhon_common::Result;

pub async fn run(query: String) -> Result<()> {
    println!("Searching for: {}", query);
    // TODO: Call D-Bus service to search
    Ok(())
}
