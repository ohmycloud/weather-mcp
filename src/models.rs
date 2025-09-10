use crate::utils::{format_alerts, format_forecast};
use reqwest::StatusCode;
use rmcp::{
    ErrorData as McpError, RoleServer, ServerHandler,
    handler::server::{
        router::{prompt::PromptRouter, tool::ToolRouter},
        wrapper::Parameters,
    },
    model::*,
    model::{CallToolResult, Content, ServerCapabilities, ServerInfo},
    prompt, prompt_handler, prompt_router, schemars,
    service::RequestContext,
    tool, tool_handler, tool_router,
};
use serde::Deserialize;

const NWS_API_BASE: &str = "https://api.weather.gov";
const USER_AGENT: &str = "weather-app/1.0";

#[derive(Debug, Deserialize)]
pub struct FeatureProps {
    pub event: String,
    #[serde(rename = "areaDesc")]
    pub area_desc: String,
    pub severity: String,
    pub status: String,
    pub headline: String,
}

#[derive(Debug, Deserialize)]
pub struct Feature {
    pub properties: FeatureProps,
}

#[derive(Debug, Deserialize)]
pub struct AlertResponse {
    pub features: Vec<Feature>,
}

#[derive(Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
pub struct ExamplePromptArgs {
    /// A message to put in the prompt
    pub message: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct State {
    pub area: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct PointsRequest {
    #[schemars(description = "Latitude of the location in decimal format")]
    pub latitude: String,
    #[schemars(description = "Longitude of the location in decimal format")]
    pub longitude: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct PointsProps {
    pub forecast: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct PointsResponse {
    pub properties: PointsProps,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct Period {
    pub name: String,
    pub temperature: i32,
    #[serde(rename = "temperatureUnit")]
    pub temperature_unit: String,
    #[serde(rename = "windSpeed")]
    pub wind_speed: String,
    #[serde(rename = "windDirection")]
    pub wind_direction: String,
    #[serde(rename = "shortForecast")]
    pub short_forecast: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct GridPointsProps {
    pub periods: Vec<Period>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct GridPointsResponse {
    pub properties: GridPointsProps,
}

#[derive(Debug, Clone)]
pub struct Weather {
    client: reqwest::Client,
    tool_router: ToolRouter<Weather>,
    prompt_router: PromptRouter<Weather>,
}

#[tool_handler]
#[prompt_handler]
impl ServerHandler for Weather {
    fn get_info(&self) -> ServerInfo {
        ServerInfo {
            instructions: Some("A simple weather forecaster".into()),
            capabilities: ServerCapabilities::builder()
                .enable_tools()
                .enable_prompts()
                .build(),
            ..Default::default()
        }
    }
}

#[tool_router]
impl Weather {
    pub fn new() -> Self {
        let client = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .build()
            .expect("Failed to create HTTP client");

        Self {
            client,
            tool_router: Self::tool_router(),
            prompt_router: Self::prompt_router(),
        }
    }

    async fn make_request<T>(&self, url: &str) -> Result<T, String>
    where
        T: serde::de::DeserializeOwned,
    {
        tracing::info!("Making request to: {}", url);
        let response = self
            .client
            .get(url)
            .send()
            .await
            .map_err(|err| format!("Request failed: {}", err))?;

        tracing::info!("Received response: {:?}", response);

        match response.status() {
            StatusCode::OK => response
                .json::<T>()
                .await
                .map_err(|err| format!("Failed to parse response: {}", err)),
            status => Err(format!("Request failed with status: {}", status)),
        }
    }

    #[tool(description = "Get weather alerts for a US state")]
    async fn get_alerts(
        &self,
        Parameters(State { area }): Parameters<State>,
    ) -> Result<CallToolResult, McpError> {
        tracing::info!("Received request for weather alerts in state: {}", area);

        let url = format!("{}/alerts/active?area={}", NWS_API_BASE, area);
        match self.make_request::<AlertResponse>(&url).await {
            Ok(alerts) => Ok(CallToolResult::success(vec![Content::text(format_alerts(
                &alerts.features,
            ))])),
            Err(err) => {
                tracing::error!("Failed to fetch alerts: {}", err);
                Ok(CallToolResult::success(vec![Content::text(
                    "No alerts found or an error occurred".to_string(),
                )]))
            }
        }
    }

    #[tool(description = "Get forecast using latitude and longitude coordinates")]
    async fn get_forecast(
        &self,
        Parameters(PointsRequest {
            latitude,
            longitude,
        }): Parameters<PointsRequest>,
    ) -> Result<CallToolResult, McpError> {
        tracing::info!(
            "Received coordinates: (latitude = {}, longitude = {})",
            latitude,
            longitude
        );

        let points_url = format!("{}/points/{},{}", NWS_API_BASE, latitude, longitude);
        let points_result = self.make_request::<PointsResponse>(&points_url).await;
        let points = match points_result {
            Ok(points) => points,
            Err(err) => {
                tracing::error!("Failed to fetch points: {}", err);
                return Ok(CallToolResult::success(vec![Content::text(
                    "No forecast found or an error occurred".to_string(),
                )]));
            }
        };

        match self
            .make_request::<GridPointsResponse>(&points.properties.forecast)
            .await
        {
            Ok(forecast) => Ok(CallToolResult::success(vec![Content::text(
                format_forecast(&forecast.properties.periods),
            )])),
            Err(err) => {
                tracing::error!("Failed to fetch forecast: {}", err);
                Ok(CallToolResult::success(vec![Content::text(
                    "No forecast found or an error occurred".to_string(),
                )]))
            }
        }
    }
}

#[prompt_router]
impl Weather {
    /// This is an example prompt that takes one required argument, message
    #[prompt(name = "alert_prompt")]
    async fn alert_prompt(
        &self,
        Parameters(args): Parameters<ExamplePromptArgs>,
        _ctx: RequestContext<RoleServer>,
    ) -> Result<Vec<PromptMessage>, McpError> {
        let prompt = format!("Get the weather alerts for area: '{}'", args.message);
        Ok(vec![PromptMessage {
            role: PromptMessageRole::User,
            content: PromptMessageContent::text(prompt),
        }])
    }
}
