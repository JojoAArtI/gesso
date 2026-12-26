use gesso_api::ApiError;
use std::sync::mpsc;
use std::time::Duration;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE};

type Job = Box<dyn FnOnce() + Send>;

/// One COM thread that runs jobs in order.
pub struct Sta(mpsc::Sender<Job>);

impl Sta {
    pub fn start() -> Self {
        let (tx, rx) = mpsc::channel::<Job>();
        std::thread::Builder::new()
            .name("gesso-com".into())
            .spawn(move || {
                unsafe {
                    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
                }
                for job in rx {
                    // A panic in one job must not take the thread, and so the shell, down.
                    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job));
                }
            })
            .expect("can't start a thread");
        Self(tx)
    }

    /// Don't call this from inside a job.
    pub fn run<T: Send + 'static>(
        &self,
        job: impl FnOnce() -> Result<T, ApiError> + Send + 'static,
    ) -> Result<T, ApiError> {
        let (tx, rx) = mpsc::channel();
        self.0
            .send(Box::new(move || {
                let _ = tx.send(job());
            }))
            .map_err(ApiError::failed)?;
        rx.recv_timeout(Duration::from_secs(20))
            .map_err(|_| ApiError::failed("Windows took too long to answer"))?
    }
}
