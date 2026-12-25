#![cfg(windows)]

mod app;
mod process;

pub use process::{Launch, Running, StartError, start};
