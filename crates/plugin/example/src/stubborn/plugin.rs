use std::process::{Command, Stdio};
use std::time::Duration;

use mivia_plugin_sdk::{CallError, Plugin};
use serde_json::{Value, json};

const LONG: Duration = Duration::from_mins(10);

pub(crate) struct Stubborn;

impl Plugin for Stubborn {
    async fn call(&self, method: &str, _payload: Value) -> Result<Value, CallError> {
        match method {
            "wait" => {
                tokio::time::sleep(LONG).await;
                Ok(Value::Null)
            }
            "block" => {
                std::thread::sleep(LONG);
                Ok(Value::Null)
            }
            "helper" => {
                let mut helper = Command::new("ping");
                helper.args(["-n", "600", "127.0.0.1"]);
                let helper = helper.stdout(Stdio::null()).stdin(Stdio::null()).spawn()?;
                Ok(json!(helper.id()))
            }
            _ => Err(CallError::UnknownMethod),
        }
    }
}
