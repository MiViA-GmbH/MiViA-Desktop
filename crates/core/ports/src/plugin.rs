use async_trait::async_trait;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginFolder {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveImage {
    pub folder_id: String,
    pub staged_name: String,
    pub file_name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PluginError {
    Gone,
    UnknownMethod,
    InvalidPayload(String),
    Failed(String),
}

#[async_trait]
pub trait PluginApp: Send + Sync {
    async fn folders(&self) -> Result<Vec<PluginFolder>, String>;
    async fn save_image(&self, image: SaveImage) -> Result<String, String>;
}
