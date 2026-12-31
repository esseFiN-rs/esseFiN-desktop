//! The message bus of the desktop.

use std::sync::Arc;

use zbus::Connection;
use zbus::connection::Builder;

/// How to reach it.
#[derive(Clone)]
pub struct Bus(Arc<dyn Fn() -> Builder<'static> + Send + Sync>);

impl Bus {
    /// The one of the person's session.
    pub fn session() -> Self {
        Self(Arc::new(Builder::session))
    }

    pub(super) fn builder(&self) -> Builder<'static> {
        (self.0)()
    }

    pub(super) async fn connect(&self) -> zbus::Result<Connection> {
        self.builder().build().await
    }
}

/// A bus of two: whatever connects to it has one other end, which the test holds.
#[cfg(test)]
pub mod pair {
    use std::os::unix::net::UnixStream;
    use std::sync::mpsc::{Receiver, channel};
    use std::sync::Mutex;
    use std::time::Duration;

    use essefin_engine::runtime;

    use super::*;

    /// The other ends, in the order of the connections.
    pub struct Ends(Receiver<UnixStream>);

    pub fn bus() -> (Bus, Ends) {
        let (tell, ends) = channel();
        let tell = Mutex::new(tell);
        let builder = move || {
            let (near, far) = UnixStream::pair().unwrap();
            _ = tell.lock().unwrap().send(far);
            Builder::unix_stream(near).server(zbus::Guid::generate()).p2p()
        };
        (Bus(Arc::new(builder)), Ends(ends))
    }

    /// A desktop's screen saver. It tells who asked it to wait, and when that is over.
    pub struct Saver(pub std::sync::mpsc::Sender<String>);

    #[zbus::interface(name = "org.freedesktop.ScreenSaver")]
    impl Saver {
        fn inhibit(&self, who: String, why: String) -> u32 {
            _ = self.0.send(format!("{who} {why}"));
            7
        }
        fn un_inhibit(&self, cookie: u32) {
            _ = self.0.send(format!("over {cookie}"));
        }
    }

    impl Ends {
        /// The next one, with what `more` puts on it. None: nothing connects.
        pub fn next(&self, more: impl FnOnce(Builder<'static>) -> Builder<'static>) -> Option<Connection> {
            let far = self.0.recv_timeout(Duration::from_secs(1)).ok()?;
            Some(runtime::handle().block_on(async move { more(Builder::unix_stream(far).p2p()).build().await }).unwrap())
        }
    }
}
