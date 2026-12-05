use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Read},
    path::PathBuf,
    process::Command,
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Config {
    directory: PathBuf,
    account: String,
    hostname: Option<String>,
    disable_existing_shares: bool,
}
#[derive(Deserialize, Serialize)]
struct Share {
    path: String,
    smb_shared: u8,
    smb_guest_access: u8,
    smb_read_only: u8,
    smb_sealed: u8,
    smb_name: String,
}
#[derive(Serialize)]
struct Step {
    program: String,
    args: Vec<String>,
}
fn command(program: &str, args: &[&str]) -> Result<String> {
    let out = Command::new(program).args(args).output()?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr)
            .trim()
            .to_string()
            .into());
    }
    Ok(String::from_utf8(out.stdout)?.trim().to_string())
}
fn step(program: &str, args: Vec<String>) -> Step {
    Step {
        program: program.to_string(),
        args,
    }
}
fn plan(c: &Config, shares: &BTreeMap<String, Share>) -> Result<Vec<Step>> {
    if c.account.len() > 32
        || c.account.is_empty()
        || !c
            .account
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    {
        return Err("Use a local sharing-only account name".into());
    }
    if let Some(name) = &c.hostname
        && (name.is_empty()
            || name.len() > 63
            || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
    {
        return Err("Invalid Bonjour hostname".into());
    }
    if !c.directory.is_absolute()
        || c.directory.is_symlink()
        || fs::read_to_string(c.directory.join(".firevault-managed"))? != "review-share-v1\n"
    {
        return Err("Choose the managed review library".into());
    }
    let mut steps = Vec::new();
    for (name, s) in shares {
        if name == "FireVault" {
            if s.path != c.directory.to_string_lossy() {
                return Err("Existing FireVault share has a different path".into());
            }
            continue;
        }
        if s.smb_shared == 1 {
            if !c.disable_existing_shares {
                return Err(format!("Existing share must be reviewed before enabling SMB: {name}; pass disableExistingShares only after reviewing the saved plan").into());
            }
            steps.push(step(
                "/usr/sbin/sharing",
                vec!["-e".into(), name.clone(), "-s".into(), "000".into()],
            ));
        }
    }
    let mut args = if shares.contains_key("FireVault") {
        vec!["-e".into(), "FireVault".into()]
    } else {
        vec![
            "-a".into(),
            c.directory.to_string_lossy().to_string(),
            "-n".into(),
            "FireVault".into(),
        ]
    };
    args.extend(
        [
            "-S",
            "FireVault",
            "-s",
            "001",
            "-g",
            "000",
            "-R",
            "1",
            "-E",
            "1",
        ]
        .map(str::to_string),
    );
    steps.push(step("/usr/sbin/sharing", args));
    steps.push(step(
        "/usr/bin/find",
        vec![
            c.directory.to_string_lossy().to_string(),
            "-type".into(),
            "d".into(),
            "-exec".into(),
            "/bin/chmod".into(),
            "+a".into(),
            firevault_core::share_access::rule(&c.account, true)?,
            "{}".into(),
            "+".into(),
        ],
    ));
    // Files are hard links: this read ACL intentionally also grants this account read access to their source inode.
    steps.push(step(
        "/bin/chmod",
        vec![
            "-R".into(),
            "+a".into(),
            format!(
                "user:{} allow read,readattr,readextattr,readsecurity",
                c.account
            ),
            c.directory.to_string_lossy().to_string(),
        ],
    ));
    if let Some(name) = &c.hostname {
        steps.push(step(
            "/usr/sbin/scutil",
            vec!["--set".into(), "LocalHostName".into(), name.clone()],
        ));
    }
    steps.push(step(
        "/bin/launchctl",
        vec!["enable".into(), "system/com.apple.smbd".into()],
    ));
    Ok(steps)
}
fn run() -> Result<()> {
    let apply = std::env::args().skip(1).any(|a| a == "--apply");
    let mut input = String::new();
    io::stdin().take(65536).read_to_string(&mut input)?;
    let c: Config = serde_json::from_str(&input)?;
    let shares: BTreeMap<String, Share> =
        serde_json::from_str(&command("/usr/sbin/sharing", &["-l", "-f", "json"])?)?;
    let steps = plan(&c, &shares)?;
    if !apply {
        println!(
            "{}",
            serde_json::to_string_pretty(
                &serde_json::json!({"steps":steps,"existingShares":shares,"requiresAdministrator":true,"requiresSharingOnlyAccount":c.account,"publishesNothing":true})
            )?
        );
        return Ok(());
    }
    if command("/usr/bin/id", &["-u"])? != "0" {
        return Err("Administrator authentication required; run this helper using sudo".into());
    }
    let user = format!("/Users/{}", c.account);
    let account = command(
        "/usr/bin/dscl",
        &[".", "-read", &user, "UserShell", "NFSHomeDirectory"],
    )?;
    if !account.contains("/usr/bin/false") || !account.contains("/dev/null") {
        return Err("Create a Sharing Only account in System Settings first; no passwords are accepted by this helper".into());
    }
    for s in steps {
        command(
            &s.program,
            &s.args.iter().map(String::as_str).collect::<Vec<_>>(),
        )?;
    }
    if !Command::new("/bin/launchctl")
        .args(["print", "system/com.apple.smbd"])
        .output()?
        .status
        .success()
    {
        command(
            "/bin/launchctl",
            &[
                "bootstrap",
                "system",
                "/System/Library/LaunchDaemons/com.apple.smbd.plist",
            ],
        )?;
    }
    command("/bin/launchctl", &["kickstart", "system/com.apple.smbd"])?;
    println!(
        "{}",
        serde_json::json!({"configured":true,"account":c.account,"readOnly":true,"guest":false,"encrypted":true,"iPhonePlaybackVerified":false})
    );
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
