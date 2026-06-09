//! Login flow helper.

use serde_json::{json, Value};

use crate::client::Client;
use crate::error::Result;
use crate::v11::V11Client;

/// Onboarding flow state.
#[derive(Debug, Clone, Default)]
pub struct Flow {
    /// Guest token.
    pub guest_token: String,
    /// Last response.
    pub response: Option<Value>,
}

impl Flow {
    /// Create flow state for a guest token.
    pub fn new(guest_token: impl Into<String>) -> Self {
        Self {
            guest_token: guest_token.into(),
            response: None,
        }
    }

    /// Execute task.
    pub async fn execute_task(
        &mut self,
        client: &Client,
        subtask_input: Option<Value>,
        params: Option<Vec<(String, String)>>,
        data: Option<Value>,
    ) -> Result<()> {
        let v11 = V11Client::new(client.clone());
        let input = subtask_input.map(|value| json!([value]));
        let response = v11
            .onboarding_task(
                &self.guest_token,
                self.token().map(ToOwned::to_owned),
                input,
                params,
                data.unwrap_or_else(|| json!({})),
            )
            .await?;
        self.response = Some(response);
        Ok(())
    }

    /// SSO init.
    pub async fn sso_init(&mut self, client: &Client, provider: &str) -> Result<()> {
        let v11 = V11Client::new(client.clone());
        v11.sso_init(provider, &self.guest_token).await?;
        Ok(())
    }

    /// Flow token.
    pub fn token(&self) -> Option<&str> {
        self.response
            .as_ref()
            .and_then(|v| v.get("flow_token"))
            .and_then(Value::as_str)
    }

    /// Current task id.
    pub fn task_id(&self) -> Option<&str> {
        self.response
            .as_ref()
            .and_then(|v| v.get("subtasks"))
            .and_then(Value::as_array)
            .and_then(|a| a.first())
            .and_then(|v| v.get("subtask_id"))
            .and_then(Value::as_str)
    }
}
