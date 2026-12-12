use std::collections::HashSet;
use std::time::Duration;

use serde::Deserialize;

use crate::contract::{ModelRef, Tier};
use crate::endpoint::Endpoint;
use crate::manifest::{Model, RawModel};
use crate::refusal::Refusal;

/// The limit used when the document sets none.
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Debug, Deserialize)]
struct RawService {
    name: String,
    host: String,
    model_ref: String,
    endpoint: String,
    #[serde(default)]
    capabilities: Vec<String>,
    tier: Tier,
}

#[derive(Debug, Deserialize)]
struct Raw {
    default_timeout_secs: Option<u64>,
    #[serde(default)]
    model: Vec<RawModel>,
    #[serde(default)]
    service: Vec<RawService>,
}

/// A service whose endpoint is local and whose model is in the manifest.
#[derive(Debug, Clone)]
pub struct Service {
    name: String,
    host: String,
    model_ref: String,
    endpoint: Endpoint,
    capabilities: Vec<String>,
    tier: Tier,
}

impl Service {
    /// The capability handle callers use.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Host alias where the model runs. The endpoint is still the local end of any forward.
    #[must_use]
    pub fn host(&self) -> &str {
        &self.host
    }

    /// The manifest id of the model it serves.
    #[must_use]
    pub fn model_ref(&self) -> &str {
        &self.model_ref
    }

    /// The local endpoint.
    #[must_use]
    pub fn endpoint(&self) -> &Endpoint {
        &self.endpoint
    }

    /// What it can do, such as `chat_json`.
    #[must_use]
    pub fn capabilities(&self) -> &[String] {
        &self.capabilities
    }

    /// The ladder rung it serves.
    #[must_use]
    pub fn tier(&self) -> Tier {
        self.tier
    }
}

/// The manifest and the services, accepted whole or not at all.
#[derive(Debug)]
pub struct Registry {
    timeout: Duration,
    models: Vec<Model>,
    services: Vec<Service>,
}

impl Registry {
    /// Parse and check a registry document.
    ///
    /// # Errors
    ///
    /// Returns the first [`Refusal`]: an endpoint that is not local, a model without a
    /// pinned revision or file hashes, a format outside safetensors, GGUF and ONNX
    /// without a complete audit, a service naming an unknown model, or a repeated id.
    /// Nothing is partly accepted.
    pub fn parse(text: &str) -> Result<Self, Refusal> {
        let raw: Raw = toml::from_str(text).map_err(|e| Refusal::Parse(e.message().to_owned()))?;
        let models = raw
            .model
            .into_iter()
            .map(Model::check)
            .collect::<Result<Vec<_>, _>>()?;
        let timeout = match raw.default_timeout_secs {
            None => DEFAULT_TIMEOUT,
            Some(secs @ 1..=600) => Duration::from_secs(secs),
            Some(_) => {
                return Err(Refusal::Parse(
                    "default_timeout_secs must be between 1 and 600".to_owned(),
                ))
            }
        };
        let mut seen = HashSet::new();
        for m in &models {
            if !seen.insert(m.model_ref()) {
                return Err(Refusal::Duplicate {
                    kind: "model",
                    name: m.model_ref().to_owned(),
                });
            }
        }
        let mut services: Vec<Service> = Vec::new();
        for s in raw.service {
            let known = models.iter().any(|m| m.model_ref() == s.model_ref);
            if !known || s.tier == Tier::Cloud {
                return Err(Refusal::UnknownModel {
                    service: s.name,
                    model: s.model_ref,
                });
            }
            if services.iter().any(|x| x.name == s.name) {
                return Err(Refusal::Duplicate {
                    kind: "service",
                    name: s.name,
                });
            }
            services.push(Service {
                endpoint: Endpoint::parse(&s.endpoint)?,
                name: s.name,
                host: s.host,
                model_ref: s.model_ref,
                capabilities: s.capabilities,
                tier: s.tier,
            });
        }
        Ok(Self {
            timeout,
            models,
            services,
        })
    }

    /// The one time limit for a client call, from `default_timeout_secs` at the top of the
    /// document, or 20 s. There is no per-task limit yet.
    #[must_use]
    pub fn default_timeout(&self) -> Duration {
        self.timeout
    }

    /// Every accepted model.
    #[must_use]
    pub fn models(&self) -> &[Model] {
        &self.models
    }

    /// Every accepted service.
    #[must_use]
    pub fn services(&self) -> &[Service] {
        &self.services
    }

    /// The model exactly as pinned in the manifest, for a tier runner to report.
    #[must_use]
    pub fn pinned_model(&self, model_ref: &str) -> Option<ModelRef> {
        self.models
            .iter()
            .find(|m| m.model_ref() == model_ref)
            .map(Model::pinned)
    }
}
