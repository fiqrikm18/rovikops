# SSH first-run usability

Date: 2026-12-23
Status: approved

## Intent

Make a first `rovik user@host` connection work without explicit flags when the
user already has normal OpenSSH credentials, while keeping host-key
verification fail-closed outside interactive prompts.

## Goals

- Discover `~/.ssh/id_ed25519`, `id_ecdsa`, and `id_rsa` when no key path is
  given.
- Try keys held by ssh-agent.
- Prompt for an encrypted key passphrase and for an account password through
  front-end callbacks.
- Ask before trusting an unknown host key, show its SHA256 fingerprint, and
  append it to `known_hosts` only after explicit approval.
- Keep `rovik-ssh` free of terminal assumptions so the CLI and future GUI can
  supply their own prompts.

## Non-goals

- Parsing `~/.ssh/config`.
- Generating keys, retrying wrong passphrases or passwords, or prompting for
  host certificates. Certificate trust stays with `@cert-authority` entries.
- Adding prompts to the GUI placeholder.

## Approaches

Chosen: add front-end callbacks to `ConnectOptions`. `rovik-ssh` owns default
identity discovery, agent access, key and password resolution, and host-key
confirmation. `rovik-cli` implements the callbacks on the terminal.

Rejected: read prompts directly inside `rovik-ssh`. That couples the SSH
integration to terminal input and blocks non-terminal front ends. Rejected:
resolve credentials and host keys in `rovik-cli`. That duplicates SSH rules
and makes fail-closed behavior depend on every front end. Rejected: trust
unknown hosts automatically. The callback is opt-in and non-interactive
callers keep the current rejection.

## Design

### Public API in `rovik-ssh`

Existing `ConnectOptions` keeps its fields and gains three optional callbacks:

- `password_prompt: Option<PasswordPrompt>` where
  `PasswordPrompt = Arc<dyn Fn(user: &str, host: &str) -> io::Result<String> + Send + Sync>`.
- `passphrase_prompt: Option<PassphrasePrompt>` where
  `PassphrasePrompt = Arc<dyn Fn(path: &Path) -> io::Result<String> + Send + Sync>`.
- `host_key_confirmation_handler: Option<HostKeyConfirmationHandler>` where
  `HostKeyConfirmationHandler = Arc<dyn Fn(&UnknownHostKey) -> io::Result<bool> + Send + Sync>`.

`UnknownHostKey` carries `host`, `port`, `algorithm`, and the OpenSSH SHA256
`fingerprint` (`SHA256:<base64>`). Approval appends the server key; refusal
returns `Error::HostKeyRejected`. Without a handler, `Error::UnknownHostKey`
stays the result. `Debug` output redacts prompt handlers like the existing
password field.

Callbacks run on blocking worker threads, matching the keyboard-interactive
handler.

### Credentials and auth order

- An explicit `key_path` uses only that key, with `openssh_cert_path` when
  given. Otherwise public-key auth uses ssh-agent identities followed by the
  first existing files in order: `id_ed25519`, `id_ecdsa`, `id_rsa`.
- Unix connects to the agent through `SSH_AUTH_SOCK`. Windows tries the
  OpenSSH named pipe and then Pageant. Agent connection or identity-list
  failures mean no agent credentials, not a connection error.
- Encrypted private keys load once with no passphrase. If the key is
  encrypted, `passphrase_prompt` is called once and loading is retried with
  the answer. Without a prompt the load error surfaces.
- Password auth uses `password` when present; otherwise `password_prompt` is
  called when password auth is attempted. Without either, password auth is
  unavailable.
- Method order stays public key (certificate then key), password,
  keyboard-interactive. An explicit `authenticate_method` never silently
  falls back; partial success may continue with a remaining method.

### Host keys

Verification stays fail-closed. Only plain keys rejected as unknown are offered
to the confirmation handler. Changed keys, revoked keys, unreadable
`known_hosts`, and rejected certificates never prompt. Approval appends
`<host> <algorithm> <base64>` or `<[host]:port> ...` to `~/.ssh/known_hosts`,
creating `~/.ssh` when needed and adding a separating newline when the file
lacks one.

### CLI

`rovik-cli/src/prompt.rs` supplies hidden-input prompts on stderr for passwords
and passphrases, plus host-key confirmation. Unknown-host text shows host and
port, key algorithm, and fingerprint; only an explicit `yes` (case-insensitive)
approves.

## Tests

- Identity discovery returns existing files in preference order.
- Encrypted key loading prompts with the key path, succeeds with the right
  passphrase, fails without a prompt or with a wrong one, and skips the prompt
  for unencrypted keys.
- Password resolution prefers the configured value, prompts with user and
  host when needed, and reports no credential without either.
- Host-key confirmation is invoked with the SHA256 fingerprint, refusal leaves
  `known_hosts` untouched, approval appends a reusable entry, and changed or
  revoked keys never prompt.
- CLI confirmation text contains the fingerprint and only `yes` approves.
