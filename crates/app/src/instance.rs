//! Single-instance start-up glue and the cross-thread inbox (standard/full).
//!
//! [`claim`] tries to become the primary instance through
//! [`app_core::single_instance`]. A second launch forwards its arguments to
//! the primary and exits; the primary starts a background listener that pushes
//! forwarded argument lists into an [`Inbox`], which the foreground task in
//! [`crate::app`] drains to apply `app://` URLs to the running window.
//!
//! [`Inbox`] is a tiny single-consumer async queue whose [`InboxSender`] is
//! `Send`: pushing from the listener thread stores the message and wakes the
//! foreground task's waker, so the GPUI run loop is woken on the main thread.

use std::{
    collections::VecDeque,
    future::Future,
    path::Path,
    pin::Pin,
    sync::{Arc, Mutex, PoisonError},
    task::{Context, Poll, Waker},
};

use app_core::{
    paths::AppPaths,
    single_instance::{Acquire, ServerHandle, SingleInstance},
};

/// Outcome of the single-instance check at start-up.
pub enum Startup {
    /// Another instance owns the endpoint and received our arguments; exit now.
    Forwarded,
    /// This process is the primary instance.
    Primary {
        /// Keeps the endpoint listener alive; `None` when hand-off could not
        /// start and the app runs as a plain single window.
        server: Option<ServerHandle>,
        /// Human-readable reason when `server` is `None`.
        warning: Option<String>,
    },
}

/// Tries to claim the single-instance endpoint for `paths` (standard/full).
///
/// Uses [`AppPaths::instance_socket`] to find the endpoint path.
#[must_use]
pub fn claim(paths: &AppPaths, args: &[String], inbox: &Inbox) -> Startup {
    let socket = paths.instance_socket(app_core::APP_ID);
    claim_with_socket(&socket, args, inbox)
}

/// [`claim`] with an explicit endpoint path, so tests do not depend on
/// environment variables.
#[must_use]
pub fn claim_with_socket(socket: &Path, args: &[String], inbox: &Inbox) -> Startup {
    match SingleInstance::acquire(socket, args) {
        Ok(Acquire::Forwarded) => Startup::Forwarded,
        Ok(Acquire::Primary(server)) => {
            let sender = inbox.sender();
            match server.start(move |args| sender.push(args)) {
                Ok(handle) => Startup::Primary {
                    server: Some(handle),
                    warning: None,
                },
                Err(error) => Startup::Primary {
                    server: None,
                    warning: Some(format!("single-instance listener failed: {error}")),
                },
            }
        }
        Err(error) => Startup::Primary {
            server: None,
            warning: Some(format!("single-instance unavailable: {error}")),
        },
    }
}

#[derive(Default)]
struct InboxState {
    queue: VecDeque<Vec<String>>,
    waker: Option<Waker>,
}

/// Async single-consumer queue fed by the single-instance listener thread.
#[derive(Clone)]
pub struct Inbox {
    state: Arc<Mutex<InboxState>>,
}

/// `Send` handle used by the listener thread to post forwarded arguments.
#[derive(Clone)]
pub struct InboxSender {
    state: Arc<Mutex<InboxState>>,
}

impl Inbox {
    /// Creates an empty inbox.
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(InboxState::default())),
        }
    }

    /// Returns a `Send` handle for pushing messages from another thread.
    #[must_use]
    pub fn sender(&self) -> InboxSender {
        InboxSender {
            state: Arc::clone(&self.state),
        }
    }

    /// Removes the next queued message without waiting.
    #[must_use]
    pub fn try_recv(&self) -> Option<Vec<String>> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.queue.pop_front()
    }

    /// Waits for the next forwarded message.
    #[must_use]
    pub fn recv(&self) -> InboxFuture {
        InboxFuture {
            state: Arc::clone(&self.state),
        }
    }
}

impl Default for Inbox {
    fn default() -> Self {
        Self::new()
    }
}

impl InboxSender {
    /// Queues `message` and wakes a waiting [`Inbox::recv`] future.
    pub fn push(&self, message: Vec<String>) {
        let waker = {
            let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            state.queue.push_back(message);
            state.waker.take()
        };
        if let Some(waker) = waker {
            waker.wake();
        }
    }
}

/// Future returned by [`Inbox::recv`].
pub struct InboxFuture {
    state: Arc<Mutex<InboxState>>,
}

impl Future for InboxFuture {
    type Output = Vec<String>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let this = self.get_mut();
        let mut state = this.state.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(message) = state.queue.pop_front() {
            return Poll::Ready(message);
        }
        state.waker = Some(cx.waker().clone());
        Poll::Pending
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn inbox_delivers_messages_in_order_across_senders() {
        let inbox = Inbox::new();
        assert_eq!(inbox.try_recv(), None);
        let first = inbox.sender();
        let second = inbox.sender();
        first.push(vec!["one".to_owned()]);
        second.push(vec!["two".to_owned(), "--flag".to_owned()]);
        assert_eq!(inbox.try_recv(), Some(vec!["one".to_owned()]));
        assert_eq!(
            inbox.try_recv(),
            Some(vec!["two".to_owned(), "--flag".to_owned()])
        );
        assert_eq!(inbox.try_recv(), None);
    }
}
