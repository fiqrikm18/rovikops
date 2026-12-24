//! Provider metadata contract and capability vocabulary.

/// An operation class an integration can support.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Capability {
    /// Interactive shell sessions.
    Shell,
    /// Non-interactive remote command execution.
    Command,
    /// File transfer.
    FileTransfer,
    /// Container operations.
    Containers,
    /// Kubernetes cluster operations.
    Kubernetes,
    /// Database operations.
    Database,
}

/// Metadata contract every integration crate implements.
///
/// The trait reports what an integration supports today without exposing its
/// protocol types or opening a connection. Front ends and future orchestration
/// code can list capabilities without depending on every integration crate.
pub trait Provider {
    /// Stable integration identifier, for example `"ssh"`.
    fn id(&self) -> &'static str;

    /// Capabilities this integration supports today.
    fn capabilities(&self) -> &'static [Capability];
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestProvider;

    impl Provider for TestProvider {
        fn id(&self) -> &'static str {
            "test"
        }

        fn capabilities(&self) -> &'static [Capability] {
            &[Capability::Shell]
        }
    }

    #[test]
    fn provider_exposes_id_and_capabilities() {
        let provider = TestProvider;

        assert_eq!(provider.id(), "test");
        assert_eq!(provider.capabilities(), &[Capability::Shell]);
    }
}
