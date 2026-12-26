#[cfg(windows)]
#[path = "../image.rs"]
mod image;
#[cfg(windows)]
mod plugin;

#[cfg(windows)]
#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), mivia_plugin_sdk::RunError> {
    mivia_plugin_sdk::run(plugin::Microscope::new).await
}

#[cfg(not(windows))]
fn main() {}
