use crate::client::SSHClient;
use crate::config::Config;
use omnissh_core::{Error, Result};
use std::sync::Arc;

pub(crate) struct Session {
    session: russh::client::Handle<SSHClient>,
}

impl Session {
    pub async fn connect(clientConfig: Config) -> Result<Self> {
        let config = russh::client::Config::default();
        let config = Arc::new(config);
        let sh = SSHClient {};
        let session = russh::client::connect(config, clientConfig.to_socket_addrs(), sh)
            .await
            .map_err(|err| Error::remote("connect", err))?;

        Ok(Self { session })
    }

    pub async fn close(&mut self) -> Result<()> {
        self.session
            .disconnect(russh::Disconnect::ByApplication, "", "English")
            .await
            .map_err(|err| Error::remote("disconnect", err))?;

        Ok(())
    }
}
