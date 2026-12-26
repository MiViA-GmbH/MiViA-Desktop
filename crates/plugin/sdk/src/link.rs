use std::io;
use std::pin::Pin;
use std::task::{Context, Poll};

use hyper_util::rt::TokioIo;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::sync::oneshot;
use tonic::Status;
use tonic::transport::server::{Connected, Router};
use tonic::transport::{Channel, Endpoint, Error, Uri};

pub const MAX_MESSAGE_BYTES: usize = 64 * 1024 * 1024;

struct Link<T> {
    io: T,
    _open: oneshot::Sender<()>,
}

pub struct Closed(oneshot::Receiver<()>);

impl Closed {
    pub async fn wait(self) {
        drop(self.0.await);
    }
}

pub fn is_lost(status: &Status) -> bool {
    let mut source = std::error::Error::source(status);
    let local = source.is_some();
    while let Some(error) = source {
        if let Some(error) = error.downcast_ref::<h2::Error>() {
            return !error.is_reset();
        }
        source = error.source();
    }
    local
}

pub async fn connect<T>(io: T) -> Result<Channel, Error>
where
    T: AsyncRead + AsyncWrite + Send + Unpin + 'static,
{
    let mut only = Some(TokioIo::new(io));
    let connector = tower::service_fn(move |_: Uri| {
        let io = only.take();
        async move { io.ok_or_else(|| io::Error::from(io::ErrorKind::NotConnected)) }
    });
    Endpoint::from_static("http://plugin")
        .connect_with_connector(connector)
        .await
}

pub async fn serve<T>(router: Router, io: T) -> Result<Closed, Error>
where
    T: AsyncRead + AsyncWrite + Send + Unpin + 'static,
{
    let (open, closed) = oneshot::channel();
    let link = Link { io, _open: open };
    let incoming = tokio_stream::once(Ok::<_, io::Error>(link));
    router.serve_with_incoming(incoming).await?;
    Ok(Closed(closed))
}

impl<T> Connected for Link<T> {
    type ConnectInfo = ();

    fn connect_info(&self) -> Self::ConnectInfo {}
}

impl<T: AsyncRead + Unpin> AsyncRead for Link<T> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.io).poll_read(cx, buffer)
    }
}

impl<T: AsyncWrite + Unpin> AsyncWrite for Link<T> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.io).poll_write(cx, bytes)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.io).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.io).poll_shutdown(cx)
    }
}
