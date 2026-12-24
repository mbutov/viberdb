//! HTTPS downloads: the Viber package, viberdb releases.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::Path;
use std::time::Duration;

use ureq::ResponseExt;

use crate::base::error::{Error, IoContext, Result};

pub fn agent() -> ureq::Agent {
    agent_within(Duration::from_secs(60))
}

/// An agent whose connection and reads give up after `limit`.
fn agent_within(limit: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(limit))
        .timeout_per_read(Some(limit))
        .user_agent(concat!("viberdb/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

/// The body of `url` written to `dest` (its directory is created).
pub fn download(url: &str, dest: &Path) -> Result<()> {
    if let Some(d) = dest.parent() {
        fs::create_dir_all(d).at(d)?;
    }
    let resp = agent().get(url).call().map_err(|e| Error::Msg(format!("{url}: {e}")))?;
    let mut body = resp.into_body();
    let mut f = File::create(dest).at(dest)?;
    io::copy(&mut body.as_reader(), &mut f)?;
    f.flush()?;
    Ok(())
}

/// The body of `url` as text.
pub fn text(url: &str) -> Result<String> {
    let resp = agent().get(url).call().map_err(|e| Error::Msg(format!("{url}: {e}")))?;
    let mut s = String::new();
    resp.into_body().as_reader().read_to_string(&mut s)?;
    Ok(s)
}

/// Where `url` leads after its redirects (e.g. releases/latest to releases/tag/<tag>).
pub fn final_url(url: &str) -> Result<String> {
    let resp = agent().head(url).call().map_err(|e| Error::Msg(format!("{url}: {e}")))?;
    Ok(resp.get_uri().to_string())
}

/// final_url() that gives up after `limit` (the background check for a new release).
pub fn final_url_within(url: &str, limit: Duration) -> Result<String> {
    let resp = agent_within(limit).head(url).call().map_err(|e| Error::Msg(format!("{url}: {e}")))?;
    Ok(resp.get_uri().to_string())
}
