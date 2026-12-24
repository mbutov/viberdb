//! `backup --follow --log FILE` (spec 018 FR-007): stdout and stderr appended to one file, each line
//! with the local time in front, for a service whose output nobody keeps (the task at logon on Windows).

use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::sync::{Arc, Mutex};

use crate::base::error::{IoContext, Result};
use crate::base::paths::{self, abspath};

/// The writers for stdout and stderr, both into the file.
pub fn open(file: &str) -> Result<(Box<dyn Write>, Box<dyn Write>)> {
    let path = abspath(paths::expand_user(file));
    let f = OpenOptions::new().create(true).append(true).open(&path).at(&path)?;
    paths::chmod(&path, 0o600).at(&path)?;
    let shared = Arc::new(Mutex::new(f));
    Ok((Box::new(Stamped::new(shared.clone())), Box::new(Stamped::new(shared))))
}

/// Whole lines into the shared file, each with the time in front.
struct Stamped {
    file: Arc<Mutex<File>>,
    line: Vec<u8>,
}

impl Stamped {
    fn new(file: Arc<Mutex<File>>) -> Stamped {
        Stamped { file, line: Vec::new() }
    }
}

impl Write for Stamped {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.line.extend_from_slice(buf);
        while let Some(end) = self.line.iter().position(|&b| b == b'\n') {
            let rest = self.line.split_off(end + 1);
            let stamp = chrono::Local::now().format("%Y-%m-%d %H:%M:%S ").to_string();
            let mut f = self.file.lock().map_err(|_| io::Error::other("the log is poisoned"))?;
            f.write_all(stamp.as_bytes())?;
            f.write_all(&self.line)?;
            self.line = rest;
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.lock().map_err(|_| io::Error::other("the log is poisoned"))?.flush()
    }
}
