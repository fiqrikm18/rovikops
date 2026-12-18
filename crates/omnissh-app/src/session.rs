use crate::client::SSHClient;
use std::path::Path;
use std::sync::Arc;
use tokio::net::ToSocketAddrs;

struct Session {
    session: russh::client::Handle<SSHClient>,
}

impl Session {
    async fn connect<P, A>(
        key_path: P,
        user: impl Into<String>,
        openssh_cert_path: Option<P>,
        addrs: A,
    ) -> anyhow::Result<Self>
    where
        P: AsRef<Path>,
        A: ToSocketAddrs,
    {
        let config = russh::client::Config::default();
        let config = Arc::new(config);
        let sh = SSHClient {};
        let session = russh::client::connect(config, addrs, sh).await?;

        Ok(Self { session })
    }

    async fn close(&mut self) -> anyhow::Result<()> {
        self.session
            .disconnect(russh::Disconnect::ByApplication, "", "English")
            .await?;

        Ok(())
    }
}
