use crate::client::SSHClient;
use crate::config::Config;
use omnissh_core::{Error, Result};
use russh::MethodSet;
use std::sync::Arc;

pub(crate) struct Session {
    session: russh::client::Handle<SSHClient>,
}

impl Session {
    pub async fn connect(client_config: Config) -> Result<Self> {
        let config = russh::client::Config::default();
        let config = Arc::new(config);
        let sh = SSHClient::new(client_config.host().to_string(), client_config.port())?;
        let mut session = russh::client::connect(config, client_config.to_socket_addrs(), sh)
            .await
            .map_err(Error::from)?;

        authenticate(&mut session, &client_config).await?;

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

async fn authenticate(
    session: &mut russh::client::Handle<SSHClient>,
    config: &Config,
) -> Result<()> {
    println!("Authenticating on {}", config.host());
    println!("Method set list {:#?}", MethodSet::client_supported());
    Ok(())
}
