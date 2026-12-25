use std::time::Duration;

use serde_json::Value;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::time::timeout;
use tonic::transport::{Channel, Server};

use super::{CallError, Plugin, Service};
use crate::link::{self, Closed};
use crate::v1::CallRequest;
use crate::v1::plugin_client::PluginClient;
use crate::v1::plugin_server::PluginServer;

const SOON: Duration = Duration::from_secs(2);

struct Moving(UnboundedSender<&'static str>);

impl Drop for Moving {
    fn drop(&mut self) {
        self.0.send("halted").ok();
    }
}

struct Stage(UnboundedSender<&'static str>);

impl Plugin for Stage {
    async fn call(&self, method: &str, payload: Value) -> Result<Value, CallError> {
        if method == "echo" {
            return Ok(payload);
        }
        let _moving = Moving(self.0.clone());
        self.0.send("moving").ok();
        std::future::pending().await
    }
}

async fn linked() -> (
    PluginClient<Channel>,
    Closed,
    UnboundedReceiver<&'static str>,
) {
    let (send, events) = unbounded_channel();
    let (ours, theirs) = tokio::io::duplex(4096);
    let router = Server::builder().add_service(PluginServer::new(Service(Stage(send))));
    let closed = link::serve(router, theirs).await.unwrap();
    let client = PluginClient::new(link::connect(ours).await.unwrap());
    (client, closed, events)
}

fn request(method: &str) -> CallRequest {
    CallRequest {
        method: method.to_owned(),
        payload_json: "[1]".to_owned(),
    }
}

#[tokio::test]
async fn a_cancelled_call_drops_the_work_and_keeps_the_link() {
    let (mut client, _closed, mut events) = linked().await;
    let mut other = client.clone();
    let call = tokio::spawn(async move { client.call(request("move")).await.is_ok() });
    assert_eq!(timeout(SOON, events.recv()).await.unwrap(), Some("moving"));
    call.abort();
    assert_eq!(timeout(SOON, events.recv()).await.unwrap(), Some("halted"));
    let answer = other.call(request("echo")).await.unwrap().into_inner();
    assert_eq!(answer.payload_json, "[1]");
}

#[tokio::test]
async fn the_link_reports_when_the_app_lets_go() {
    let (client, closed, _events) = linked().await;
    drop(client);
    timeout(SOON, closed.wait()).await.unwrap();
}
