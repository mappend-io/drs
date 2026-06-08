use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

#[derive(Clone, Default)]
pub struct RunningJobs {
    inner: Arc<Mutex<HashMap<Uuid, CancellationToken>>>,
}

impl RunningJobs {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn count(&self) -> usize {
        self.inner.lock().unwrap().len()
    }

    pub fn insert(&self, id: Uuid, token: CancellationToken) {
        self.inner.lock().unwrap().insert(id, token);
    }

    pub fn remove(&self, id: &Uuid) {
        self.inner.lock().unwrap().remove(id);
    }

    pub fn ids(&self) -> Vec<Uuid> {
        self.inner.lock().unwrap().keys().copied().collect()
    }

    pub fn cancel(&self, id: &Uuid) -> bool {
        if let Some(token) = self.inner.lock().unwrap().get(id) {
            token.cancel();
            true
        } else {
            false
        }
    }

    pub fn cancel_all(&self) {
        let map = self.inner.lock().unwrap();
        for token in map.values() {
            token.cancel();
        }
    }
}

pub struct JobRegistration {
    pub registry: RunningJobs,
    pub id: Uuid,
}

impl Drop for JobRegistration {
    fn drop(&mut self) {
        self.registry.remove(&self.id);
    }
}
