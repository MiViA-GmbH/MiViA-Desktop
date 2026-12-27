use parking_lot::Mutex;
use tauri::async_runtime::JoinHandle;

#[derive(Default)]
pub(crate) struct Workers(Mutex<Vec<JoinHandle<()>>>);

impl Workers {
    pub(crate) fn track(&self, worker: JoinHandle<()>) {
        self.0.lock().push(worker);
    }

    pub(crate) async fn stop(&self) {
        let workers = std::mem::take(&mut *self.0.lock());
        for worker in &workers {
            worker.abort();
        }
        for worker in workers {
            drop(worker.await);
        }
    }
}

impl Drop for Workers {
    fn drop(&mut self) {
        for worker in self.0.get_mut().drain(..) {
            worker.abort();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use tauri::async_runtime::{block_on, spawn};

    use super::Workers;

    async fn endless(held: Arc<()>) {
        std::future::pending::<()>().await;
        drop(held);
    }

    #[test]
    fn stopped_workers_have_ended_although_someone_still_holds_them() {
        let held = Arc::new(());
        let workers = Arc::new(Workers::default());
        let holder = Arc::clone(&workers);
        workers.track(spawn(endless(Arc::clone(&held))));
        workers.track(spawn(endless(Arc::clone(&held))));
        block_on(workers.stop());
        assert_eq!(Arc::strong_count(&held), 1);
        drop(holder);
    }
}
