use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs,
    io::{self, Read, Write},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Input {
    root: PathBuf,
    directory: PathBuf,
    recovery: PathBuf,
    state: PathBuf,
    sources: Vec<PathBuf>,
    items: Vec<Item>,
    sharing_account: Option<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Item {
    id: String,
    source: PathBuf,
    name: String,
    group: String,
    bytes: u64,
    modified_ns: String,
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Entry {
    id: String,
    relative: String,
    inode: u64,
    device: u64,
}
#[derive(Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct State {
    version: u32,
    entries: Vec<Entry>,
    skipped: Vec<String>,
    recovered: usize,
}
fn save(path: &Path, bytes: &[u8]) -> Result<()> {
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    fs::rename(tmp, path)?;
    Ok(())
}
fn safe_name(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_alphanumeric() || " ._-".contains(c) {
                c
            } else {
                '_'
            }
        })
        .take(110)
        .collect()
}
fn owned_dir(path: &Path, root: &Path) -> Result<()> {
    if path.is_symlink() {
        return Err("Directory symlink rejected".into());
    }
    fs::create_dir_all(path)?;
    if !fs::canonicalize(path)?.starts_with(root) {
        return Err("Directory outside mounted root".into());
    }
    Ok(())
}
fn read_state(p: &Path) -> Result<State> {
    match fs::read(p) {
        Ok(b) => {
            let s: State = serde_json::from_slice(&b)?;
            if s.version != 1 {
                return Err("Unsupported share state".into());
            }
            Ok(s)
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(State::default()),
        Err(e) => Err(e.into()),
    }
}
fn source_ok(item: &Item, allowed: &[PathBuf], device: u64) -> Result<fs::Metadata> {
    let real = fs::canonicalize(&item.source)?;
    if !allowed.iter().any(|p| real.starts_with(p)) {
        return Err("Source outside catalog roots".into());
    }
    let m = fs::metadata(real)?;
    let ns = (m.mtime() as i128) * 1_000_000_000 + m.mtime_nsec() as i128;
    if !m.is_file()
        || m.dev() != device
        || m.len() != item.bytes
        || ns.to_string() != item.modified_ns
    {
        return Err("Changed or cross-volume source".into());
    }
    Ok(m)
}
fn publish(input: &Input, item: &Item, allowed: &[PathBuf], device: u64) -> Result<Entry> {
    if ![
        "01 Review needed",
        "02 Shortlisted edits",
        "03 Episode cuts",
        "04 Selected sources",
    ]
    .contains(&item.group.as_str())
    {
        return Err("Invalid share group".into());
    }
    if !(32..=36).contains(&item.id.len())
        || !item.id.bytes().all(|c| c.is_ascii_hexdigit() || c == b'-')
    {
        return Err("Invalid asset ID".into());
    }
    let info = source_ok(item, allowed, device)?;
    let folder = input.directory.join(&item.group);
    owned_dir(&folder, &input.root)?;
    if let Some(account) = &input.sharing_account {
        firevault_core::share_access::apply(&folder, account)?;
    }
    let ext = item
        .source
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !["mp4", "mov", "m4v", "mkv", "webm"].contains(&ext.as_str()) {
        return Err("Unsupported review media".into());
    }
    let relative = format!(
        "{}/{}--{}.{}",
        item.group,
        safe_name(&item.name),
        item.id,
        ext
    );
    let output = input.directory.join(&relative);
    match fs::symlink_metadata(&output) {
        Ok(m) => {
            if !m.is_file() || m.ino() != info.ino() || m.dev() != info.dev() {
                return Err("Unmanaged or changed output conflict".into());
            }
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            fs::hard_link(&item.source, &output)?;
        }
        Err(e) => return Err(e.into()),
    }
    source_ok(item, allowed, device)?;
    if let Some(account) = &input.sharing_account {
        firevault_core::share_access::apply(&output, account)?;
    }
    Ok(Entry {
        id: item.id.clone(),
        relative,
        inode: info.ino(),
        device: info.dev(),
    })
}
fn retire(input: &Input, entry: &Entry) -> Result<bool> {
    let relative = Path::new(&entry.relative);
    if relative.is_absolute()
        || relative
            .components()
            .any(|p| !matches!(p, std::path::Component::Normal(_)))
    {
        return Err("Unsafe saved share path".into());
    }
    let p = input.directory.join(relative);
    let m = match fs::symlink_metadata(&p) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e.into()),
    };
    if !m.is_file() || m.ino() != entry.inode || m.dev() != entry.device {
        return Err("Output changed; refusing removal".into());
    }
    if m.nlink() > 1 {
        fs::remove_file(p)?;
        return Ok(false);
    }
    owned_dir(&input.recovery, &input.root)?;
    let target = input.recovery.join(format!(
        "{}-{}",
        entry.inode,
        p.file_name().ok_or("Missing name")?.to_string_lossy()
    ));
    if target.exists() {
        return Err("Recovery conflict".into());
    }
    fs::rename(p, target)?;
    Ok(true)
}
fn run(input: Input) -> Result<State> {
    let root = fs::canonicalize(&input.root)?;
    if root != input.root
        || !input.directory.starts_with(&root)
        || !input.recovery.starts_with(&root)
        || input.directory == root
        || input.recovery == input.directory
    {
        return Err("Invalid mounted share paths".into());
    }
    if fs::metadata(&root)?.dev()
        == fs::metadata(root.parent().ok_or("Missing mount parent")?)?.dev()
    {
        return Err("Expected a mounted volume".into());
    }
    let device = fs::metadata(&root)?.dev();
    let allowed = input
        .sources
        .iter()
        .map(fs::canonicalize)
        .collect::<std::io::Result<Vec<_>>>()?;
    if allowed.iter().any(|p| !p.starts_with(&root) || p == &root) {
        return Err("Invalid source roots".into());
    }
    let marker = input.directory.join(".firevault-managed");
    if input.directory.exists()
        && (!marker.is_file() || fs::read_to_string(&marker)? != "review-share-v1\n")
    {
        return Err("Existing folder is not managed by FireVault".into());
    }
    owned_dir(&input.directory, &root)?;
    if let Some(account) = &input.sharing_account {
        firevault_core::share_access::apply(&input.directory, account)?;
    }
    if !marker.exists() {
        fs::write(&marker, "review-share-v1\n")?;
    }
    let previous = read_state(&input.state)?;
    let mut state = State {
        version: 1,
        ..State::default()
    };
    let mut desired = BTreeSet::new();
    for item in &input.items {
        match publish(&input, item, &allowed, device) {
            Ok(entry) => {
                desired.insert(entry.relative.clone());
                state.entries.push(entry);
            }
            Err(e) => state.skipped.push(format!("{}: {}", item.id, e)),
        }
    }
    for entry in previous.entries {
        if !desired.contains(&entry.relative) && retire(&input, &entry)? {
            state.recovered += 1;
        }
    }
    save(&input.state, &serde_json::to_vec_pretty(&state)?)?;
    Ok(state)
}
fn main() {
    let result = (|| -> Result<State> {
        let mut s = String::new();
        io::stdin().take(8 * 1024 * 1024).read_to_string(&mut s)?;
        run(serde_json::from_str(&s)?)
    })();
    match result {
        Ok(s) => println!("{}", serde_json::to_string(&s).expect("serialize state")),
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
}
