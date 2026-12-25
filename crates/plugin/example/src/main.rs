#[cfg(windows)]
mod camera;

#[cfg(windows)]
#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), mivia_plugin_sdk::RunError> {
    mivia_plugin_sdk::run(camera::Camera::new).await
}

#[cfg(not(windows))]
fn main() {}
