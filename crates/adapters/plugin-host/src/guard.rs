use std::convert::Infallible;
use std::sync::Arc;
use std::task::{Context, Poll};

use mivia_plugin_sdk::Capability;
use tonic::Status;
use tonic::body::Body;
use tonic::codegen::http::{Request, Response};
use tonic::codegen::{BoxFuture, Service};
use tonic::server::NamedService;

#[derive(Clone)]
pub(crate) struct Guard<S> {
    inner: S,
    declared: Arc<[Capability]>,
}

impl<S> Guard<S> {
    pub(crate) fn new(inner: S, declared: Vec<Capability>) -> Self {
        Self {
            inner,
            declared: declared.into(),
        }
    }
}

impl<S: NamedService> NamedService for Guard<S> {
    const NAME: &'static str = S::NAME;
}

impl<S> Service<Request<Body>> for Guard<S>
where
    S: Service<Request<Body>, Response = Response<Body>, Error = Infallible>,
    S::Future: Send + 'static,
{
    type Response = Response<Body>;
    type Error = Infallible;
    type Future = BoxFuture<Self::Response, Self::Error>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, request: Request<Body>) -> Self::Future {
        let refusal = match Capability::for_app_call(request.uri().path()) {
            Some(needed) if self.declared.contains(&needed) => None,
            Some(needed) => Some(Status::permission_denied(format!(
                "the plugin did not declare {}",
                needed.as_str()
            ))),
            None => Some(Status::unimplemented("the app does not know this call")),
        };
        match refusal {
            None => Box::pin(self.inner.call(request)),
            Some(status) => Box::pin(std::future::ready(Ok(status.into_http()))),
        }
    }
}
