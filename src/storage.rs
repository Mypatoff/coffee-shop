//! Plain text files with one record per line.

use std::fs;
use std::io::{self, ErrorKind};
use std::path::Path;

/// A file that doesn't exist yet counts as empty.
pub fn read<T>(path: &Path, parse: impl Fn(&str) -> Option<T>) -> io::Result<Vec<T>> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    text.lines()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty())
        .map(|(i, line)| {
            parse(line).ok_or_else(|| {
                let message = format!("can't understand line {}: {line}", i + 1);
                io::Error::new(ErrorKind::InvalidData, message)
            })
        })
        .collect()
}

/// Writes a new file and swaps it in, so a crash can't leave half a file.
pub fn write(path: &Path, lines: impl Iterator<Item = String>) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let temporary = path.with_extension("tmp");
    fs::write(
        &temporary,
        lines.map(|line| line + "\n").collect::<String>(),
    )?;
    fs::rename(&temporary, path)
}
