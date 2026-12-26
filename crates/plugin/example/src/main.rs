#[cfg(windows)]
mod export;
#[cfg(windows)]
mod image;
#[cfg(windows)]
mod plugin;

#[cfg(windows)]
#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), mivia_plugin_sdk::RunError> {
    mivia_plugin_sdk::run(plugin::Example::new).await
}

#[cfg(not(windows))]
fn main() {}
