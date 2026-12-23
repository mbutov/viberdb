//! `docs [--full]`: the documentation for agents from the binary.

use clap::Args;

use super::Status;
use crate::base::error::Result;
use crate::out::Sink;
use crate::setup::bundle;

#[derive(Args)]
pub struct Params {
    /// the whole documentation (llms-full.txt)
    #[arg(long)]
    pub full: bool,
}

pub fn run(p: &Params, sink: &mut dyn Sink) -> Result<Status> {
    sink.line(if p.full { bundle::LLMS_FULL } else { bundle::LLMS }.trim_end())?;
    Ok(Status::Ok)
}
