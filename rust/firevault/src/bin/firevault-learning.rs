use std::io::{self, Read};
fn main() -> firevault_core::Result<()> {
    let mut input = Vec::new();
    io::stdin().take(65537).read_to_end(&mut input)?;
    if input.len() > 65536 {
        return Err("Learning request exceeds 64 KiB.".into());
    }
    let report = firevault_core::learning::report(serde_json::from_slice(&input)?)?;
    println!("{}", serde_json::to_string(&report)?);
    Ok(())
}
