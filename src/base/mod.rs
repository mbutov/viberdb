//! The base of the program: the error type, paths, what differs between the platforms, interruption,
//! value and SQLite helpers. It uses no other layer.

pub mod config;
pub mod error;
pub mod hash;
pub mod interrupt;
pub mod json;
pub mod paths;
pub mod platform;
pub mod sqlite;
pub mod url;
