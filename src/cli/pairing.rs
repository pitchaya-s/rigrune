//! Pairing lets another computer connect over SSH with no SSH setup.
//!
//! `rigrune pair` prints a one-time code holding this computer's address,
//! account, SSH host key and a new key that may only run
//! `rigrune serve-stdio`. The computer that pastes the code connects with
//! that key and swaps it for one it generated itself, so a code stops working
//! once used. An unused code expires after ten minutes.

use crate::Library;
use anyhow::{Context, Result, bail, ensure};
use base64::{
    Engine,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    process::Command,
};

const PREFIX: &str = "RR1-";
const LIFETIME: i64 = 600;
const HOST_KEYS: [&str; 3] = [
    "/etc/ssh/ssh_host_ed25519_key.pub",
    "/etc/ssh/ssh_host_ecdsa_key.pub",
    "/etc/ssh/ssh_host_rsa_key.pub",
];

/// What a pairing code tells the computer that pastes it.
#[derive(Debug, PartialEq)]
pub(super) struct Code {
    pub id: String,
    /// Ed25519 seed followed by its public key, as OpenSSH stores them.
    pub key: [u8; 64],
    pub user: String,
    pub host: String,
    pub port: u16,
    pub name: String,
    /// The SSH server's public key, such as `ssh-ed25519 AAAA…`.
    pub host_key: String,
}

/// Sent with the first request over a pairing key, or to end a pairing.
#[derive(Serialize, Deserialize, Clone)]
#[serde(tag = "step", rename_all = "lowercase")]
pub(super) enum Handshake {
    Accept { key: String, name: String },
    Forget,
}

impl Code {
    pub fn encode(&self) -> Result<String> {
        let mut out = vec![1];
        out.extend(hex(&self.id)?);
        out.extend(self.key);
        out.extend(self.port.to_be_bytes());
        for field in [&self.user, &self.host, &self.name] {
            out.push(u8::try_from(field.len()).context("Field too long")?);
            out.extend(field.as_bytes());
        }
        let blob = host_key_blob(&self.host_key)?;
        out.extend(u16::try_from(blob.len())?.to_be_bytes());
        out.extend(blob);
        Ok(format!("{PREFIX}{}", URL_SAFE_NO_PAD.encode(out)))
    }

    pub fn decode(text: &str) -> Result<Self> {
        let text: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        let invalid = "This isn't a complete pairing code. Run rigrune pair on the other computer and copy all of it.";
        let body = text.strip_prefix(PREFIX).context(invalid)?;
        let data = URL_SAFE_NO_PAD.decode(body).ok().context(invalid)?;
        let mut r = Reader(&data);
        let parse = |r: &mut Reader| -> Result<Self> {
            ensure!(r.take(1)? == [1], "This pairing code needs a newer RigRune");
            let id = r.take(8)?.iter().map(|b| format!("{b:02x}")).collect();
            let key = r.take(64)?.try_into()?;
            let port = u16::from_be_bytes(r.take(2)?.try_into()?);
            let mut field = || -> Result<String> {
                let len = r.take(1)?[0] as usize;
                Ok(String::from_utf8(r.take(len)?.to_vec())?)
            };
            let (user, host, name) = (field()?, field()?, field()?);
            let len = u16::from_be_bytes(r.take(2)?.try_into()?) as usize;
            let blob = r.take(len)?;
            let kind = String::from_utf8(Reader(blob).string()?.to_vec())?;
            ensure!(r.0.is_empty());
            Ok(Self {
                id,
                key,
                user,
                host,
                port,
                name,
                host_key: format!("{kind} {}", STANDARD.encode(blob)),
            })
        };
        let code = parse(&mut r).ok().context(invalid)?;
        ensure!(
            valid_user(&code.user) && valid_host(&code.host) && code.port > 0,
            invalid
        );
        host_key_blob(&code.host_key).context(invalid)?;
        Ok(code)
    }
}

struct Reader<'a>(&'a [u8]);
impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        ensure!(self.0.len() >= n, "Truncated data");
        let (head, tail) = self.0.split_at(n);
        self.0 = tail;
        Ok(head)
    }
    fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_be_bytes(self.take(4)?.try_into()?))
    }
    fn string(&mut self) -> Result<&'a [u8]> {
        let len = self.u32()? as usize;
        self.take(len)
    }
}

fn put(out: &mut Vec<u8>, data: &[u8]) {
    out.extend((data.len() as u32).to_be_bytes());
    out.extend(data);
}

fn hex(text: &str) -> Result<Vec<u8>> {
    ensure!(text.len() == 16, "Invalid pairing ID");
    (0..16)
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).context("Invalid pairing ID"))
        .collect()
}

pub(super) fn valid_user(user: &str) -> bool {
    !user.is_empty()
        && user.len() <= 32
        && !user.starts_with('-')
        && user
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
}

/// A hostname or an IPv4 or IPv6 address.
pub(super) fn valid_host(host: &str) -> bool {
    !host.is_empty()
        && host.len() <= 253
        && !host.starts_with(['-', '.'])
        && (host
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b".-".contains(&c))
            || host.parse::<std::net::Ipv6Addr>().is_ok())
}

/// The key blob of an SSH public key line, checked against its type.
fn host_key_blob(line: &str) -> Result<Vec<u8>> {
    let mut parts = line.split_whitespace();
    let (Some(kind), Some(data)) = (parts.next(), parts.next()) else {
        bail!("Invalid SSH key")
    };
    ensure!(
        matches!(
            kind,
            "ssh-ed25519"
                | "ecdsa-sha2-nistp256"
                | "ecdsa-sha2-nistp384"
                | "ecdsa-sha2-nistp521"
                | "ssh-rsa"
        ),
        "Unsupported SSH key type {kind}"
    );
    let blob = STANDARD.decode(data)?;
    ensure!(
        Reader(&blob).string()? == kind.as_bytes(),
        "Invalid SSH key"
    );
    Ok(blob)
}

/// A public key line for an Ed25519 key, without a comment.
pub(super) fn public_key(key: &[u8; 64]) -> String {
    let mut blob = Vec::new();
    put(&mut blob, b"ssh-ed25519");
    put(&mut blob, &key[32..]);
    format!("ssh-ed25519 {}", STANDARD.encode(blob))
}

/// Check that `line` is an Ed25519 public key and return its type and data.
pub(super) fn ed25519_line(line: &str) -> Result<String> {
    let mut parts = line.split_whitespace();
    let kind = parts.next().unwrap_or_default();
    ensure!(kind == "ssh-ed25519", "Pairing needs an Ed25519 key");
    let data = parts.next().unwrap_or_default();
    let blob = host_key_blob(&format!("{kind} {data}"))?;
    let mut r = Reader(&blob);
    r.string()?;
    ensure!(
        r.string()?.len() == 32 && r.0.is_empty(),
        "Invalid Ed25519 key"
    );
    Ok(format!("{kind} {data}"))
}

/// An unencrypted OpenSSH private key file for an Ed25519 key.
pub(super) fn private_key(key: &[u8; 64], comment: &str) -> Result<String> {
    let mut public = Vec::new();
    put(&mut public, b"ssh-ed25519");
    put(&mut public, &key[32..]);
    let check = getrandom::u32().map_err(|_| anyhow::anyhow!("No entropy"))?;
    let mut private = Vec::new();
    private.extend(check.to_be_bytes());
    private.extend(check.to_be_bytes());
    put(&mut private, b"ssh-ed25519");
    put(&mut private, &key[32..]);
    put(&mut private, key);
    put(&mut private, comment.as_bytes());
    for pad in 1.. {
        if private.len() % 8 == 0 {
            break;
        }
        private.push(pad);
    }
    let mut data = b"openssh-key-v1\0".to_vec();
    put(&mut data, b"none");
    put(&mut data, b"none");
    put(&mut data, b"");
    data.extend(1u32.to_be_bytes());
    put(&mut data, &public);
    put(&mut data, &private);
    let text = STANDARD.encode(data);
    let mut out = String::from("-----BEGIN OPENSSH PRIVATE KEY-----\n");
    for line in text.as_bytes().chunks(70) {
        out.push_str(std::str::from_utf8(line)?);
        out.push('\n');
    }
    out.push_str("-----END OPENSSH PRIVATE KEY-----\n");
    Ok(out)
}

/// The seed and public key of an unencrypted OpenSSH Ed25519 private key.
fn read_private_key(text: &str) -> Result<[u8; 64]> {
    let body: String = text.lines().filter(|l| !l.starts_with("-----")).collect();
    let data = STANDARD.decode(body.trim())?;
    let mut r = Reader(&data);
    ensure!(r.take(15)? == b"openssh-key-v1\0", "Unknown key format");
    ensure!(r.string()? == b"none", "Encrypted key");
    r.string()?;
    r.string()?;
    ensure!(r.u32()? == 1, "Expected one key");
    r.string()?;
    let mut p = Reader(r.string()?);
    ensure!(p.u32()? == p.u32()?, "Corrupt key");
    ensure!(p.string()? == b"ssh-ed25519", "Expected an Ed25519 key");
    p.string()?;
    Ok(p.string()?.try_into()?)
}

/// Generate an Ed25519 key with OpenSSH. Returns the seed and public key.
pub(super) fn generate(path: &Path, comment: &str) -> Result<[u8; 64]> {
    let status = Command::new(crate::system::tool("ssh-keygen"))
        .args(["-q", "-t", "ed25519", "-N", "", "-C", comment, "-f"])
        .arg(path)
        .stdin(std::process::Stdio::null())
        .status()
        .context("ssh-keygen isn't installed. Install OpenSSH.")?;
    ensure!(status.success(), "ssh-keygen couldn't create a key");
    read_private_key(&fs::read_to_string(path)?)
}

fn now() -> i64 {
    time::OffsetDateTime::now_utc().unix_timestamp()
}

/// Write a file that only this user can read, replacing it atomically.
pub(super) fn write_private(path: &Path, text: &str) -> Result<()> {
    let dir = path.parent().context("No parent directory")?;
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    file.write_all(text.as_bytes())?;
    file.as_file().sync_all()?;
    file.persist(path)?;
    Ok(())
}

// The computer that runs `rigrune pair`.

#[derive(Serialize, Deserialize)]
struct Entry {
    /// The computer that connects, once paired.
    name: String,
    created: i64,
    paired: Option<i64>,
}

fn records(library: &Library) -> PathBuf {
    library.root.join("pairings.json")
}

fn load(library: &Library) -> Result<BTreeMap<String, Entry>> {
    match fs::read_to_string(records(library)) {
        Ok(text) => Ok(serde_json::from_str(&text)?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
        Err(e) => Err(e.into()),
    }
}

fn save(library: &Library, entries: &BTreeMap<String, Entry>) -> Result<()> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&library.root)?;
    write_private(&records(library), &serde_json::to_string_pretty(entries)?)
}

fn tag(id: &str) -> String {
    format!("rigrune:{id}")
}

/// Rewrite ~/.ssh/authorized_keys, keeping every line `keep` accepts.
fn edit_keys(home: &Path, keep: impl Fn(&str) -> bool, add: Option<String>) -> Result<()> {
    let dir = home.join(".ssh");
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&dir)?;
    let path = dir.join("authorized_keys");
    let text = match fs::symlink_metadata(&path) {
        Ok(meta) => {
            ensure!(
                meta.file_type().is_file(),
                "~/.ssh/authorized_keys isn't a regular file, so RigRune can't add a key to it"
            );
            fs::read_to_string(&path)?
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.into()),
    };
    let mut lines: Vec<&str> = text.lines().filter(|l| keep(l)).collect();
    if let Some(line) = &add {
        lines.push(line);
    }
    let mut out = lines.join("\n");
    if !out.is_empty() {
        out.push('\n');
    }
    write_private(&path, &out)
}

fn ours(line: &str, id: &str) -> bool {
    line.split_whitespace().last() == Some(&tag(id))
}

/// An authorized_keys line that lets `key` run only this pairing's server.
fn restricted(id: &str, key: &str) -> Result<String> {
    let program = crate::system::program()?;
    let program = program
        .to_str()
        .context("RigRune's path isn't valid UTF-8")?;
    ensure!(
        !program.contains(['\'', '"', '\\', '\n']),
        "RigRune is installed in a path with quotes. Move it, then pair again."
    );
    Ok(format!(
        "restrict,command=\"'{program}' serve-stdio --paired {id}\" {key} {}",
        tag(id)
    ))
}

/// Remove pairings whose code was never used in time.
fn expire(library: &Library, entries: &mut BTreeMap<String, Entry>) -> Result<()> {
    let stale: Vec<String> = entries
        .iter()
        .filter(|(_, e)| e.paired.is_none() && now() - e.created > LIFETIME)
        .map(|(id, _)| id.clone())
        .collect();
    if !stale.is_empty() {
        edit_keys(&library.home, |l| !stale.iter().any(|id| ours(l, id)), None)?;
        for id in stale {
            entries.remove(&id);
        }
        save(library, entries)?;
    }
    Ok(())
}

fn host_name() -> String {
    let system = rustix::system::uname();
    let name = system.nodename().to_string_lossy();
    if valid_host(&name) {
        name.into()
    } else {
        "computer".into()
    }
}

/// The address other computers most likely use to reach this one.
fn address() -> (String, u16) {
    // Signed in over SSH: the address and port that connection used.
    if let Ok(connection) = std::env::var("SSH_CONNECTION") {
        let parts: Vec<&str> = connection.split_whitespace().collect();
        if let [_, _, host, port] = parts[..]
            && let Ok(port) = port.parse()
            && valid_host(host)
        {
            return (host.to_owned(), port);
        }
    }
    // The address of the interface that leads to other networks. Connecting
    // a UDP socket sends nothing.
    let ip = std::net::UdpSocket::bind("0.0.0.0:0")
        .and_then(|s| s.connect("192.0.2.1:9").and(s.local_addr()))
        .map(|a| a.ip())
        .ok()
        .filter(|ip| !ip.is_unspecified() && !ip.is_loopback());
    (ip.map(|ip| ip.to_string()).unwrap_or_else(host_name), 22)
}

fn user() -> Result<String> {
    let user = std::env::var("USER")
        .or_else(|_| std::env::var("LOGNAME"))
        .ok()
        .filter(|u| valid_user(u))
        .map(Ok)
        .unwrap_or_else(|| -> Result<String> {
            let out = Command::new(crate::system::tool("id"))
                .arg("-un")
                .output()?;
            Ok(String::from_utf8(out.stdout)?.trim().to_owned())
        })?;
    ensure!(valid_user(&user), "Couldn't tell which account this is");
    Ok(user)
}

/// Create a code for this computer and authorize its key.
pub(super) fn create(
    library: &Library,
    host: Option<String>,
    port: Option<u16>,
    host_key: Option<PathBuf>,
) -> Result<Value> {
    let mut entries = load(library)?;
    expire(library, &mut entries)?;
    let host_key = match host_key {
        Some(path) => fs::read_to_string(&path)
            .with_context(|| format!("Couldn't read {}", path.display()))?,
        None => HOST_KEYS
            .iter()
            .find_map(|path| fs::read_to_string(path).ok())
            .context(if crate::system::MACOS {
                "This Mac has no SSH server keys in /etc/ssh. Turn on Remote Login in System Settings → General → Sharing, then try again."
            } else {
                "This computer has no SSH server keys in /etc/ssh. Install and start an SSH server, such as openssh-server, then try again."
            })?,
    };
    host_key_blob(&host_key).context("That isn't an SSH public key")?;
    let (found, found_port) = address();
    let host = host.unwrap_or(found);
    ensure!(valid_host(&host), "Invalid address {host}");
    let id = format!(
        "{:016x}",
        getrandom::u64().map_err(|_| anyhow::anyhow!("No entropy"))?
    );
    let scratch = tempfile::tempdir()?;
    let key = generate(&scratch.path().join("key"), &tag(&id))?;
    let code = Code {
        id: id.clone(),
        key,
        user: user()?,
        host,
        port: port.unwrap_or(found_port),
        name: host_name(),
        host_key: host_key
            .split_whitespace()
            .take(2)
            .collect::<Vec<_>>()
            .join(" "),
    };
    let text = code.encode()?;
    edit_keys(
        &library.home,
        |l| !ours(l, &id),
        Some(restricted(&id, &public_key(&key))?),
    )?;
    entries.insert(
        id,
        Entry {
            name: String::new(),
            created: now(),
            paired: None,
        },
    );
    save(library, &entries)?;
    Ok(json!({
        "code": text,
        "address": format!("{}@{}:{}", code.user, code.host, code.port),
        "expires": LIFETIME / 60,
    }))
}

pub(super) fn list(library: &Library) -> Result<Value> {
    let mut entries = load(library)?;
    expire(library, &mut entries)?;
    Ok(json!(
        entries
            .iter()
            .map(|(id, e)| json!({
                "id": id,
                "name": e.name,
                "state": if e.paired.is_some() { "paired" } else { "waiting" },
                "since": e.paired.unwrap_or(e.created),
            }))
            .collect::<Vec<_>>()
    ))
}

pub(super) fn revoke(library: &Library, id: &str) -> Result<()> {
    let mut entries = load(library)?;
    ensure!(entries.remove(id).is_some(), "No pairing with ID {id}");
    edit_keys(&library.home, |l| !ours(l, id), None)?;
    save(library, &entries)
}

/// Whether the request may go on after a pairing key connected.
#[derive(PartialEq, Debug)]
pub(super) enum Admission {
    Continue,
    Paired,
    Forgotten,
}

/// Check a connection that used pairing key `id`, finishing or ending it.
pub(super) fn admit(library: &Library, id: &str, step: Option<&Handshake>) -> Result<Admission> {
    ensure!(
        id.len() == 16 && id.bytes().all(|c| c.is_ascii_hexdigit()),
        "Invalid pairing ID"
    );
    let mut entries = load(library)?;
    let Some(entry) = entries.get(id) else {
        bail!("This computer is no longer paired. Pair it again.")
    };
    if matches!(step, Some(Handshake::Forget)) {
        entries.remove(id);
        edit_keys(&library.home, |l| !ours(l, id), None)?;
        save(library, &entries)?;
        return Ok(Admission::Forgotten);
    }
    if entry.paired.is_some() {
        return Ok(Admission::Continue);
    }
    if now() - entry.created > LIFETIME {
        expire(library, &mut entries)?;
        bail!("This pairing code has expired. Run rigrune pair again.")
    }
    let Some(Handshake::Accept { key, name }) = step else {
        bail!("Finish pairing before sending requests")
    };
    let line = restricted(id, &ed25519_line(key)?)?;
    edit_keys(&library.home, |l| !ours(l, id), Some(line))?;
    entries.insert(
        id.to_owned(),
        Entry {
            name: super::client::safe(name).chars().take(64).collect(),
            created: entry.created,
            paired: Some(now()),
        },
    );
    save(library, &entries)?;
    Ok(Admission::Paired)
}

pub(super) fn local_name() -> String {
    host_name()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Code {
        let mut key = [7u8; 64];
        key[32..].copy_from_slice(&[9; 32]);
        let mut blob = Vec::new();
        put(&mut blob, b"ssh-ed25519");
        put(&mut blob, &[3; 32]);
        Code {
            id: "0123456789abcdef".into(),
            key,
            user: "dev".into(),
            host: "192.168.1.20".into(),
            port: 2222,
            name: "build-box".into(),
            host_key: format!("ssh-ed25519 {}", STANDARD.encode(blob)),
        }
    }

    #[test]
    fn codes_survive_line_breaks_and_reject_other_text() {
        let code = sample();
        let text = code.encode().unwrap();
        assert!(text.starts_with(PREFIX));
        let wrapped: String = text
            .chars()
            .enumerate()
            .flat_map(|(i, c)| (i % 40 == 39).then_some('\n').into_iter().chain([c]))
            .collect();
        assert_eq!(Code::decode(&format!("  {wrapped}\n")).unwrap(), code);
        assert!(Code::decode("ssh lab").is_err());
        assert!(Code::decode(&text[..text.len() - 4]).is_err());
        let mut bad = sample();
        bad.user = "-oProxyCommand=x".into();
        assert!(Code::decode(&bad.encode().unwrap()).is_err());
    }

    #[test]
    fn private_keys_round_trip_and_openssh_reads_them() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("key");
        if !crate::system::has("ssh-keygen") {
            return;
        }
        let key = generate(&path, "test").unwrap();
        let text = private_key(&key, "copy").unwrap();
        assert_eq!(read_private_key(&text).unwrap(), key);
        let copy = dir.path().join("copy");
        write_private(&copy, &text).unwrap();
        let out = Command::new(crate::system::tool("ssh-keygen"))
            .arg("-y")
            .arg("-f")
            .arg(&copy)
            .output()
            .unwrap();
        assert!(out.status.success());
        assert_eq!(
            String::from_utf8(out.stdout).unwrap().trim_end(),
            format!("{} copy", public_key(&key))
        );
    }

    #[test]
    fn hosts_and_users_cannot_carry_options() {
        for host in ["-oProxyCommand=x", "a b", "", "x\ny", "host:22"] {
            assert!(!valid_host(host), "{host}");
        }
        for host in ["build-01.lan", "10.0.0.5", "fe80::1"] {
            assert!(valid_host(host), "{host}");
        }
        assert!(!valid_user("-l"));
        assert!(valid_user("dev_1"));
    }

    #[test]
    fn pairing_keys_are_swapped_once_and_can_be_revoked() {
        let dir = tempfile::tempdir().unwrap();
        let library = Library {
            home: dir.path().join("home"),
            root: dir.path().join("data"),
        };
        fs::create_dir_all(library.home.join(".ssh")).unwrap();
        let other = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOther other@laptop";
        fs::write(
            library.home.join(".ssh/authorized_keys"),
            format!("{other}\n"),
        )
        .unwrap();
        let id = "00000000000000aa";
        let first = public_key(&[1; 64]);
        edit_keys(
            &library.home,
            |_| true,
            Some(restricted(id, &first).unwrap()),
        )
        .unwrap();
        let mut entries = BTreeMap::new();
        entries.insert(
            id.to_owned(),
            Entry {
                name: String::new(),
                created: now(),
                paired: None,
            },
        );
        save(&library, &entries).unwrap();
        let keys = || fs::read_to_string(library.home.join(".ssh/authorized_keys")).unwrap();
        assert!(admit(&library, id, None).is_err());
        let next = public_key(&[2; 64]);
        let accept = Handshake::Accept {
            key: next.clone(),
            name: "laptop".into(),
        };
        assert_eq!(
            admit(&library, id, Some(&accept)).unwrap(),
            Admission::Paired
        );
        let text = keys();
        assert!(text.starts_with(other));
        assert!(text.contains(&next) && !text.contains(&first));
        assert!(text.contains(&format!("serve-stdio --paired {id}\"")));
        assert!(
            text.lines()
                .last()
                .unwrap()
                .starts_with("restrict,command=")
        );
        assert_eq!(admit(&library, id, None).unwrap(), Admission::Continue);
        assert_eq!(list(&library).unwrap()[0]["name"], "laptop");
        assert_eq!(
            admit(&library, id, Some(&Handshake::Forget)).unwrap(),
            Admission::Forgotten
        );
        assert_eq!(keys(), format!("{other}\n"));
        assert!(admit(&library, id, None).is_err());
    }

    #[test]
    fn unused_codes_expire() {
        let dir = tempfile::tempdir().unwrap();
        let library = Library {
            home: dir.path().join("home"),
            root: dir.path().join("data"),
        };
        let id = "00000000000000bb";
        edit_keys(
            &library.home,
            |_| true,
            Some(restricted(id, &public_key(&[1; 64])).unwrap()),
        )
        .unwrap();
        let mut entries = BTreeMap::new();
        entries.insert(
            id.to_owned(),
            Entry {
                name: String::new(),
                created: now() - LIFETIME - 1,
                paired: None,
            },
        );
        save(&library, &entries).unwrap();
        let accept = Handshake::Accept {
            key: public_key(&[2; 64]),
            name: "laptop".into(),
        };
        let error = admit(&library, id, Some(&accept)).unwrap_err();
        assert!(error.to_string().contains("expired"));
        assert_eq!(
            fs::read_to_string(library.home.join(".ssh/authorized_keys")).unwrap(),
            ""
        );
        assert!(load(&library).unwrap().is_empty());
    }
}
