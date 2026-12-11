//! Global cap on parallel AI requests (`Settings.ai_concurrency`), resizable at runtime.

use std::sync::{Arc, Mutex};

use tokio::sync::{OwnedSemaphorePermit, Semaphore};

pub struct AiLimiter {
    sem: Arc<Semaphore>,
    size: Mutex<usize>,
}

impl AiLimiter {
    pub fn new(size: usize) -> Self {
        let size = size.max(1);
        Self { sem: Arc::new(Semaphore::new(size)), size: Mutex::new(size) }
    }

    pub async fn acquire(&self) -> OwnedSemaphorePermit {
        // The semaphore is never closed, so acquiring cannot fail.
        loop {
            if let Ok(p) = self.sem.clone().acquire_owned().await {
                return p;
            }
        }
    }

    pub fn resize(&self, new_size: usize) {
        let new_size = new_size.max(1);
        let mut size = self.size.lock().unwrap_or_else(|e| e.into_inner());
        if new_size > *size {
            self.sem.add_permits(new_size - *size);
        } else if new_size < *size {
            let wanted = *size - new_size;
            let forgotten = self.sem.forget_permits(wanted);
            let missing = wanted - forgotten;
            if missing > 0 {
                // Permits in use: retire them as they are released.
                let sem = self.sem.clone();
                let Ok(rt) = tokio::runtime::Handle::try_current() else {
                    *size = new_size;
                    return;
                };
                rt.spawn(async move {
                    if let Ok(p) = sem.acquire_many_owned(missing as u32).await {
                        p.forget();
                    }
                });
            }
        }
        *size = new_size;
    }
}
