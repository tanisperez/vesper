//! A service of the computer as the views see it: its last state, and what they ask of it.

use async_channel::{Receiver, Sender};
use gpui_kit::*;

pub struct Service<State, Request> {
    pub state: State,
    requests: Sender<Request>,
    _running: Task<()>,
    _changes: Task<()>,
}

impl<State: Default + Send + 'static, Request: Send + 'static> Service<State, Request> {
    /// Starts `run`, one of the services of `vesper-system`, for as long as this entity lives. The views
    /// that observe it are drawn again only when its state is another.
    pub fn new<Run: Future<Output = ()> + Send + 'static>(
        run: impl FnOnce(Receiver<Request>, Sender<State>) -> Run,
        cx: &mut Context<Self>,
    ) -> Self {
        let (requests, asked) = async_channel::unbounded();
        let (states, changes) = async_channel::unbounded();
        Self {
            state: State::default(),
            requests,
            _running: cx.background_executor().spawn(run(asked, states)),
            _changes: cx.spawn(async move |service, cx| {
                while let Ok(state) = changes.recv().await {
                    let updated = service.update(cx, |service, cx| {
                        service.state = state;
                        cx.notify();
                    });
                    if updated.is_err() {
                        break;
                    }
                }
            }),
        }
    }

    pub fn ask(&self, request: Request) {
        // It only fails when the service could not start, and it already said so.
        let _ = self.requests.try_send(request);
    }
}
