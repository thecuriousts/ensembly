use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::breaker::Breaker;
use crate::contract::ModelRef;
use crate::error::Error;
use crate::http::{self, HttpError};
use crate::registry::{Registry, Service};

const HEALTH_TTL: Duration = Duration::from_secs(30);
const HEALTH_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Debug, Default)]
struct State {
    breaker: Breaker,
    healthy_at: Option<Instant>,
}

struct Member {
    service: Service,
    model: ModelRef,
    state: Mutex<State>,
}

impl Member {
    /// A panic elsewhere must not stop the pool: the state is plain data, so a poisoned lock is still usable.
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// What a pool call returns: the value, and exactly which service and pinned model produced it.
#[derive(Debug)]
pub struct Served<T> {
    /// The value.
    pub value: T,
    /// The service that answered.
    pub service: String,
    /// Host alias of that service.
    pub host: String,
    /// The pinned model of that service, so a fallback is never credited to another model.
    pub model: ModelRef,
}

/// The services for one capability, tried in host order, each behind a health check and a breaker.
///
/// The first member in host order is always eligible. Any later host is a fallback and is
/// eligible only if its manifest row is in `verified`.
pub struct Pool {
    members: Vec<Member>,
    clock: Box<dyn Fn() -> Instant + Send + Sync>,
}

impl std::fmt::Debug for Pool {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Pool({} members)", self.members.len())
    }
}

impl Pool {
    /// A pool on the real clock.
    #[must_use]
    pub fn new(
        registry: &Registry,
        capability: &str,
        host_order: &[&str],
        verified: &[&str],
    ) -> Self {
        Self::with_clock(registry, capability, host_order, verified, Instant::now)
    }

    /// A pool on a given clock, so tests can move time by hand.
    #[must_use]
    pub fn with_clock(
        registry: &Registry,
        capability: &str,
        host_order: &[&str],
        verified: &[&str],
        clock: impl Fn() -> Instant + Send + Sync + 'static,
    ) -> Self {
        let mut found: Vec<(usize, &Service)> = registry
            .services()
            .iter()
            .filter(|s| s.capabilities().iter().any(|c| c == capability))
            .filter_map(|s| {
                host_order
                    .iter()
                    .position(|h| *h == s.host())
                    .map(|i| (i, s))
            })
            .collect();
        found.sort_by_key(|(i, _)| *i);
        let members = found
            .into_iter()
            .enumerate()
            .filter(|(n, (_, s))| *n == 0 || verified.contains(&s.model_ref()))
            .filter_map(|(_, (_, s))| {
                let model = registry.pinned_model(s.model_ref())?;
                Some(Member {
                    service: s.clone(),
                    model,
                    state: Mutex::default(),
                })
            })
            .collect();
        Self {
            members,
            clock: Box::new(clock),
        }
    }

    /// Run `call` on the first member that is allowed, healthy and succeeds.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NoHealthyService`] when every member is open, down or failed.
    pub fn call<T>(
        &self,
        call: impl Fn(&Service) -> Result<T, HttpError>,
    ) -> Result<Served<T>, Error> {
        for member in &self.members {
            if !member.state().breaker.allow((self.clock)()) {
                continue;
            }
            let outcome = self
                .ensure_healthy(member)
                .and_then(|()| call(&member.service));
            match &outcome {
                Ok(_) => member.state().breaker.succeeded(),
                Err(_) => member.state().breaker.failed((self.clock)()),
            }
            if let Ok(value) = outcome {
                let service = &member.service;
                return Ok(Served {
                    value,
                    service: service.name().to_owned(),
                    host: service.host().to_owned(),
                    model: member.model.clone(),
                });
            }
        }
        Err(Error::NoHealthyService)
    }

    /// Health is checked before the first call and again once the last good check is 30 s old.
    fn ensure_healthy(&self, member: &Member) -> Result<(), HttpError> {
        let now = (self.clock)();
        let fresh = member
            .state()
            .healthy_at
            .is_some_and(|at| now.saturating_duration_since(at) < HEALTH_TTL);
        if fresh {
            return Ok(());
        }
        http::health(member.service.endpoint(), HEALTH_TIMEOUT)?;
        member.state().healthy_at = Some(now);
        Ok(())
    }
}
