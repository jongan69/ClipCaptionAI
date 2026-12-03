use firevault_core::ReviewState;
fn main() -> firevault_core::Result<()> {
    let file = std::env::args_os()
        .nth(1)
        .ok_or("Usage: check_reviews <reviews.json>")?;
    let state = ReviewState::load(std::path::Path::new(&file))?;
    println!(
        "Validated review store version {}; {} records",
        state.version,
        state.assets.len()
    );
    Ok(())
}
