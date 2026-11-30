use vynkor_sdk::proto::{envelope, ActionResponse, ActionStatus, Envelope, PluginManifest};
use vynkor_sdk::{Plugin, VynkorClient, VynkorError};

const PLUGIN_ID: &str = "{{name}}";

fn greeting() -> Vec<u8> {
    format!(r#"{{"message":"hello from {PLUGIN_ID}"}}"#).into_bytes()
}

struct App;

impl Plugin for App {
    fn id(&self) -> &str {
        PLUGIN_ID
    }

    fn manifest(&self) -> PluginManifest {
        PluginManifest {
            actions: vec!["hello".into()],
            ..Default::default()
        }
    }

    async fn on_init(&mut self, _client: &mut VynkorClient) -> Result<(), VynkorError> {
        println!("[{PLUGIN_ID}] registered");
        Ok(())
    }

    async fn on_message(&mut self, envelope: Envelope) -> Result<Option<Envelope>, VynkorError> {
        match envelope.payload {
            Some(envelope::Payload::ActionRequest(req)) if req.action == "hello" => {
                Ok(Some(Envelope {
                    payload: Some(envelope::Payload::ActionResponse(ActionResponse {
                        action_id: req.action_id,
                        status: ActionStatus::ActionOk as i32,
                        data_json: greeting(),
                        error: String::new(),
                    })),
                    ..Default::default()
                }))
            }
            Some(envelope::Payload::ActionRequest(req)) => Ok(Some(Envelope {
                payload: Some(envelope::Payload::ActionResponse(ActionResponse {
                    action_id: req.action_id,
                    status: ActionStatus::ActionNotFound as i32,
                    data_json: Vec::new(),
                    error: format!("unknown action: {}", req.action),
                })),
                ..Default::default()
            })),
            _ => Ok(None),
        }
    }

    async fn on_shutdown(&mut self) -> Result<(), VynkorError> {
        println!("[{PLUGIN_ID}] shutting down");
        Ok(())
    }
}

#[tokio::main]
async fn main() -> Result<(), VynkorError> {
    App.run().await
}

#[cfg(test)]
mod tests {
    use super::*;
    use vynkor_sdk::proto::ActionRequest;

    fn request(action: &str) -> Envelope {
        Envelope {
            payload: Some(envelope::Payload::ActionRequest(ActionRequest {
                action_id: "a-1".into(),
                action: action.into(),
                ..Default::default()
            })),
            ..Default::default()
        }
    }

    fn response(reply: Option<Envelope>) -> ActionResponse {
        match reply.and_then(|e| e.payload) {
            Some(envelope::Payload::ActionResponse(r)) => r,
            other => panic!("expected ActionResponse, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn hello_returns_json() {
        let r = response(App.on_message(request("hello")).await.unwrap());
        assert_eq!(r.action_id, "a-1");
        assert_eq!(r.status, ActionStatus::ActionOk as i32);
        let body: serde_json::Value = serde_json::from_slice(&r.data_json).unwrap();
        assert_eq!(body["message"], format!("hello from {PLUGIN_ID}"));
    }

    #[tokio::test]
    async fn unknown_action_is_not_found() {
        let r = response(App.on_message(request("nope")).await.unwrap());
        assert_eq!(r.status, ActionStatus::ActionNotFound as i32);
    }

    #[test]
    fn manifest_matches_plugin_json() {
        let json: serde_json::Value = serde_json::from_str(include_str!("../plugin.json")).unwrap();
        let declared: Vec<&str> = json["actions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a["name"].as_str().unwrap())
            .collect();
        assert_eq!(declared, App.manifest().actions);
    }
}
