pub(crate) struct SSHClient {}

impl russh::client::Handler for SSHClient {
    type Error = russh::Error;
}
