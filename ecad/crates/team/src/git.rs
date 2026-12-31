//! A git repository as the shared place. The program has a clone for itself, in which nothing lies that is not in the copy
//! too. So it never has to merge there: it takes what is newest, adds what is missing, and tries again if others were
//! quicker.

use std::collections::HashMap;
use std::ffi::OsStr;
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The clone, beside the copy.
pub(crate) const CLONE: &str = "clone";
/// The first time, all of a large library comes.
const FOR_ALL: Duration = Duration::from_secs(900);
const USUAL: Duration = Duration::from_secs(120);

/// Whether an address means a git repository and not a folder.
pub(crate) fn is_address(address: &str) -> bool {
    let is_scp = || {
        let host = address.split_once(':').map(|(host, _)| host).filter(|h| h.len() > 1 && !h.contains(['/', '\\']));
        host.is_some_and(|h| h.contains('@') || h.contains('.'))
    };
    let is_bare = || {
        let folder = Path::new(address);
        folder.join("HEAD").is_file() && folder.join("objects").is_dir()
    };
    address.contains("://") || is_scp() || is_bare()
}

/// Runs git without ever asking a person something, and ends it if it takes too long.
fn git<S: AsRef<OsStr>>(folder: &Path, words: &[S], longest: Duration) -> Result<String, String> {
    let mut command = Command::new("git");
    command.arg("-C").arg(folder).args(["-c", "core.autocrlf=false", "-c", "commit.gpgsign=false", "-c", "core.hooksPath=/dev/null"]);
    command.args(words).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    command.env("GIT_TERMINAL_PROMPT", "0").env("LC_ALL", "C");
    if std::env::var_os("GIT_SSH_COMMAND").is_none() {
        command.env("GIT_SSH_COMMAND", "ssh -o BatchMode=yes -o ConnectTimeout=15");
    }
    // Set by a hook that this program was started from, these would lead to another repository.
    for name in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_OBJECT_DIRECTORY", "GIT_PREFIX"] {
        command.env_remove(name);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // No black window for each command.
        command.creation_flags(0x0800_0000);
    }
    let mut child = command.spawn().map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => "git is not installed on this computer".to_owned(),
        _ => format!("git cannot be started: {e}"),
    })?;
    let all = |from: Option<Box<dyn Read + Send>>| {
        std::thread::spawn(move || {
            let mut text = Vec::new();
            let _ = from.map(|mut f| f.read_to_end(&mut text));
            String::from_utf8_lossy(&text).into_owned()
        })
    };
    let out = all(child.stdout.take().map(|s| Box::new(s) as _));
    let wrong = all(child.stderr.take().map(|s| Box::new(s) as _));
    let start = Instant::now();
    let mut pause = Duration::from_millis(2);
    let status = loop {
        match child.try_wait().map_err(|e| e.to_string())? {
            Some(status) => break status,
            None if start.elapsed() > longest => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("the server does not answer".to_owned());
            }
            None => std::thread::sleep(pause),
        }
        pause = (pause * 2).min(Duration::from_millis(100));
    };
    let (out, wrong) = (out.join().unwrap_or_default(), wrong.join().unwrap_or_default());
    if status.success() {
        return Ok(out);
    }
    let is_word = |l: &&str| l.starts_with("fatal:") || l.starts_with("error:") || l.contains("denied");
    let why = wrong.lines().find(is_word).or(wrong.lines().last()).unwrap_or("no reason given");
    Err(format!("git says: {}", why.trim_start_matches("fatal: ").trim_start_matches("error: ")))
}

pub(crate) fn clone(address: &str, to: &Path) -> Result<(), String> {
    let above = to.parent().unwrap_or(Path::new("."));
    git(above, &[OsStr::new("clone"), OsStr::new("-q"), OsStr::new("--"), OsStr::new(address), to.as_os_str()], FOR_ALL).map(drop)
}

fn branch(clone: &Path) -> Result<String, String> {
    Ok(git(clone, &["symbolic-ref", "--short", "HEAD"], USUAL)?.trim().to_owned())
}

/// Makes the clone as the server is now. A repository without any commit is as good as one.
pub(crate) fn fetch(clone: &Path) -> Result<(), String> {
    if !clone.join(".git").exists() {
        return Err("its clone on this computer is gone. Leave the library and join it again".to_owned());
    }
    git(clone, &["fetch", "-q", "origin"], FOR_ALL)?;
    let there = format!("origin/{}", branch(clone)?);
    if git(clone, &["rev-parse", "-q", "--verify", &there], USUAL).is_ok() {
        git(clone, &["reset", "-q", "--hard", &there], USUAL)?;
        git(clone, &["clean", "-fdq"], USUAL)?;
    }
    Ok(())
}

/// Sends all that is new in the clone. `false` if somebody else was quicker.
pub(crate) fn push(clone: &Path, who: &str, line: &str) -> Result<bool, String> {
    git(clone, &["add", "-A"], USUAL)?;
    let branch = branch(clone)?;
    if !git(clone, &["status", "--porcelain"], USUAL)?.trim().is_empty() {
        let setting = |name: &str| git(clone, &["config", name], USUAL).map(|t| t.trim().to_owned()).unwrap_or_default();
        let who = if who.is_empty() { "Falkonda" } else { who };
        let (name, mail) = (format!("user.name={who}"), format!("user.email={}", setting("user.email")));
        git(clone, &["-c", &name, "-c", &mail, "commit", "-q", "-m", line], USUAL)?;
    }
    let there = format!("origin/{branch}");
    let at = |what: &str| git(clone, &["rev-parse", "-q", "--verify", what], USUAL).unwrap_or_default();
    let before = at(&there);
    if at("HEAD") == before {
        return Ok(true);
    }
    match git(clone, &["push", "-q", "origin", &format!("HEAD:refs/heads/{branch}")], FOR_ALL) {
        Ok(_) => Ok(true),
        Err(why) => {
            git(clone, &["fetch", "-q", "origin"], USUAL)?;
            if at(&there) == before { Err(why) } else { Ok(false) }
        }
    }
}

/// Who changed these files last, and when.
pub(crate) fn authors(clone: &Path, parts: &[String]) -> HashMap<String, (String, u64)> {
    let mut out = HashMap::new();
    let log = git(clone, &["-c", "core.quotePath=false", "log", "-n5000", "--format=%x01%an%x00%at", "--name-only"], USUAL);
    let mut now = (String::new(), 0);
    for line in log.unwrap_or_default().lines() {
        if let Some((who, when)) = line.strip_prefix('\u{1}').and_then(|l| l.split_once('\0')) {
            now = (who.to_owned(), when.parse().unwrap_or_default());
        } else if parts.iter().any(|p| p == line) {
            out.entry(line.to_owned()).or_insert_with(|| now.clone());
        }
    }
    out
}

/// What git calls the person at this computer.
pub(crate) fn own_name() -> Option<String> {
    let name = git(Path::new("."), &["config", "user.name"], USUAL).ok()?;
    Some(name.trim().to_owned()).filter(|n| !n.is_empty())
}
