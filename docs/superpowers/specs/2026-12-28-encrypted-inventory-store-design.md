# Encrypted inventory store

Date: 2026-12-28
Status: approved

## Intent

`rovik-store` persists the project and saved-connection inventory as
plaintext JSON. Project names, SSH targets/usernames, authentication
modes, and key/certificate paths are readable by any process or user with
access to the file. The user wants the store encrypted at rest and secured
against casual local reading and tampering, using the OS keychain by
default with a master-password fallback when the keychain is unavailable.

The same change moves project and connection creation out of the
navigator's inline forms into DataGrip-style modal dialogs. The user
approved both pieces together and they touch the same navigator state.

## Goals

- Encrypt the inventory file at rest with authenticated encryption
  (AES-256-GCM) so tampering is detected, not just hidden.
- Protect the encryption key with the OS keychain by default: Windows
  Credential Manager, macOS Keychain, Linux Secret Service.
- Fall back to a user-chosen master password (Argon2id-derived key) when
  the OS keychain is unavailable (headless Linux, no Secret Service
  daemon, platform error).
- Migrate an existing plaintext `inventory.json` to the encrypted format
  on first run without data loss.
- Restrict file permissions to the owning user.
- Fail closed: a decryption or authentication error never falls back to
  plaintext or silently creates an empty inventory.
- Replace the inline create/edit forms with DataGrip-style modal dialogs
  for connections and projects.

## Non-goals

- Protecting against a compromised OS account, kernel-level attacker, or
  memory scraping while the app runs.
- Hiding the file's existence or the number of projects/connections
  (file size and path remain visible).
- Multi-user or shared inventory.
- Password change, key rotation, or mode-switching UI (future work).
- A destructive "start over" reset for a lost master password or lost
  keychain entry; the 2026-12-28 decision accepts permanent lockout (see
  Recovery and lockout).
- Encrypting SSH private keys, passwords, or passphrases — the store
  never holds these.
- Explicit Windows DACL manipulation (relies on `%APPDATA%` per-user ACL).

## Anti-goals

- Never store the master password, a derived key, or the raw key in the
  file, in logs, or in `Debug` output.
- Never fall back to plaintext or an empty inventory if decryption fails.
- Never use a fixed, reused, or predictable nonce.
- Never enable the `keyring` crate's in-memory mock backend in a
  production build; a mock would silently lose the key on restart.

## Constraints

- MSRV 1.85, edition 2024.
- `unsafe_code` denied in first-party crates; all crypto via safe Rust
  crates.
- Cross-platform: Windows, macOS, Linux.
- `rovik-store` stays independent of `rovik-core`, `rovik-ssh`, and egui.
  The GUI owns the unlock dialog; the store exposes a state machine.
- Workspace lints: `missing_docs` warns on every public item; clippy
  warnings fail CI.

## Approaches

Chosen: **Hybrid** — OS keychain by default, master-password fallback
when the keychain is unavailable. The protection mode is recorded in the
file; the GUI follows that mode on every launch.

Rejected: **OS keychain only.** Transparent on a desktop session, but
fails on headless Linux or systems without a Secret Service daemon, and a
lost keychain entry bricks the file with no recovery path.

Rejected: **Master password only.** Portable and self-contained, but
prompts for a password on every launch and adds friction to the normal
desktop flow the keychain exists to remove.

Trade-off of the hybrid: two key-protection modes and two unlock paths.
The mode is fixed per file at creation time. A keychain-mode file cannot
be unlocked with a password, and a password-mode file does not touch the
keychain. This keeps the file format and unlock logic simple at the cost
of not supporting mid-life mode switching (future work via key wrapping).

For the creation dialogs, the user chose DataGrip-style structured
**Host / Port / User** fields over a single Target field. The fields are
composed into the existing `Connection.target` string, so the store model
does not change.

## Design

### File format

The encrypted file is a JSON envelope at the same path
(`inventory.json` under the platform data directory). The plaintext
`Inventory` JSON becomes the GCM ciphertext.

Keychain mode:

```json
{
  "version": 1,
  "protection": "keychain",
  "nonce": "<base64, 12 bytes>",
  "ciphertext": "<base64, AES-256-GCM ciphertext with appended 16-byte tag>"
}
```

Password mode:

```json
{
  "version": 1,
  "protection": "password",
  "kdf": {
    "algorithm": "argon2id",
    "salt": "<base64, 16 bytes>",
    "memory_kib": 19456,
    "time_cost": 2,
    "parallelism": 1
  },
  "nonce": "<base64, 12 bytes>",
  "ciphertext": "<base64>"
}
```

The `version` field distinguishes an encrypted envelope from a legacy
plaintext `Inventory` (which has no `version` or `protection` key). The
KDF parameters are stored so future parameter changes do not break
existing files. The nonce is random per save; it is not secret, but it
must never repeat for the same key.

### Crypto

- **Cipher:** AES-256-GCM via the `aes-gcm` crate. A random 96-bit nonce
  per encryption, generated with `getrandom`. The GCM tag is appended to
  the ciphertext and verified on decryption, giving tamper detection.
- **Keychain-mode key:** a random 256-bit key stored in the OS keychain
  under service `rovik`, account `inventory-key`. Generated once on
  first run with `getrandom`; subsequent launches fetch it.
- **Password-mode key:** derived from the master password via Argon2id
  (`argon2` crate). Parameters: memory 19456 KiB (19 MiB), time cost 2,
  parallelism 1 (OWASP-recommended minimum for interactive login). The
  128-bit salt is random and stored in the file. The derived 256-bit key
  is used directly as the AES-GCM key.
- **Memory hygiene:** key material and derived keys are wrapped in
  `zeroize::Zeroizing` and cleared on drop. The master password is
  accepted as `&str`, copied into a `Zeroizing<String>` in the unlock UI,
  and never logged.

### Key protection selection

On first run (no inventory file exists):

1. Try to generate a random 256-bit key and store it in the OS keychain.
2. If the keychain write succeeds → keychain mode. Encrypt a default
   inventory and write the encrypted file.
3. If the keychain write fails (no Secret Service, platform error, locked
   keychain) → password mode. The GUI prompts the user to set a master
   password (with confirmation), derives the key, encrypts, and writes
   the encrypted file.

On subsequent runs, the file's `protection` field selects the path:

- **Keychain mode:** fetch the key from the keychain, unwrap/decrypt. If
  the keychain is unavailable or the entry is missing, return a typed
  error. There is no password fallback for a keychain-mode file because
  no password-protected copy of the key exists.
- **Password mode:** prompt for the master password, derive the key,
  decrypt. A wrong password or tampered file produces an authentication
  error; the inventory is not loaded and the file is not overwritten.

### Migration

If the store finds a plaintext `inventory.json` (no `version` field, but
it parses as an `Inventory`):

1. Load it as an `Inventory`.
2. Determine key protection: try keychain; if unavailable, the GUI
   prompts for a master password.
3. Encrypt and write the encrypted file, overwriting the plaintext file
   atomically (write to a temp file, then rename).
4. If encryption or the write fails, leave the plaintext file intact and
   report the error. The app does not start with an empty inventory.

Migration cannot guarantee secure erasure of the old plaintext blocks on
SSD or in backups; that is a known limitation of in-place migration.

### Recovery and lockout

Decision (2026-12-28, user): permanent lockout is acceptable. There is
no recovery path and no destructive "start over" reset in this iteration:

- A lost or forgotten master password cannot be recovered; the encrypted
  file stays on disk untouched.
- A keychain-mode file whose entry is missing, or whose keychain is
  unreachable, shows the reason and a Retry button only.

A future iteration may add an explicit, confirm-guarded reset that
deletes the inventory, or key wrapping that allows a recovery passphrase.
Neither is built now.

### Permissions

- Unix: set the file to `0600` and the parent data directory to `0700`
  using `std::os::unix::fs::PermissionsExt` after creation.
- Windows: rely on the `%APPDATA%` per-user ACL. Setting an explicit
  restrictive DACL via `windows-sys` is future work.

### Store API

`Store` stays a stateless path holder. The unlocked key lives in a
separate session handle so the key is never duplicated by `Clone` and
never leaks through `Debug` (the current `Store` derives both). The GUI
keeps its `Inventory` as top-level state and holds an `Option` of the
session; this also lets the navigator render a locked placeholder without
a session.

```rust
/// An unlocked session: the decryption key plus the file it belongs to.
pub struct UnlockedStore {
    key: Zeroizing<[u8; 32]>,
    path: PathBuf,
}

impl UnlockedStore {
    /// Encrypt `inventory` and write it atomically to the session's path.
    pub fn save(&self, inventory: &Inventory) -> Result<()>;
}

/// The inventory plus the session that unlocked it.
pub struct Unlocked {
    pub session: UnlockedStore,
    pub inventory: Inventory,
}

pub enum OpenOutcome {
    /// Ready to use: a keychain-mode file decrypted, or the first-run
    /// keychain file created by `open`.
    Unlocked(Unlocked),
    /// An existing password-mode file. The GUI prompts for the master
    /// password, then calls `Store::unlock_with_password`.
    NeedsPassword,
    /// No protected file yet and the keychain is unavailable: either a
    /// fresh first run (`pending` is `None`) or a legacy plaintext file
    /// that could not be migrated to the keychain (`pending` is the
    /// inventory to protect). The GUI prompts the user to set a master
    /// password, then calls `Store::create_with_password`.
    NeedsSetup { pending: Option<Inventory> },
    /// A keychain-mode file exists but the keychain entry is missing or
    /// the keychain is unreachable. The GUI shows the reason and offers
    /// Retry. There is no reset or password fallback (see Recovery and
    /// lockout).
    KeychainUnavailable(String),
    /// A read, parse, or crypto error that prompting cannot fix.
    Error(String),
}

impl Store {
    /// Inspect the file and resolve the unlock state. On a first run with
    /// a working keychain this creates the encrypted keychain-mode file
    /// and returns `Unlocked`; it never writes when a password is required.
    pub fn open(&self) -> Result<OpenOutcome>;
    /// Decrypt an existing password-mode file.
    pub fn unlock_with_password(&self, password: &str) -> Result<Unlocked>;
    /// Protect `inventory` with a new master password (first run or
    /// migration fallback).
    pub fn create_with_password(&self, inventory: &Inventory, password: &str) -> Result<Unlocked>;
}
```

`open` is the only entry point that may create a file, and only in the
transparent first-run keychain case; every password path returns an
outcome instead of writing. The key is fetched once on unlock and kept in
the session (zeroized on drop); subsequent saves do not touch the
keychain.

**All saves are atomic** (write to a temp file in the same directory,
flush, then rename over the target), not just migration. With fail-closed
decryption a torn write is permanent data loss, so every write — first
run, migration, and ordinary CRUD saves — goes through the same atomic
path.

Inner payload schema versioning is deferred to the envelope `version`;
the encrypted `Inventory` itself is not separately versioned in this
iteration.

### GUI integration

`RovikApp::new` calls `Store::open`. On `NeedsPassword`, `NeedsSetup`, or
`KeychainUnavailable`, the app starts with a locked inventory and shows a
modal dialog on the first frame:

- **Password mode:** an "Enter master password" dialog with a masked
  field and an Unlock button. On success, retry the unlock and transition
  to unlocked. On failure, show the error inline and keep the dialog open.
- **Keychain unavailable:** an error dialog explaining the keychain is
  unreachable, with a Retry button. No password option is offered because
  the file has no password-protected key.
- **Password setup (`NeedsSetup`):** a "Set master password" dialog with
  two masked fields (password + confirm) and a Create button, used for a
  fresh first run and for a legacy plaintext file that could not be
  migrated to the keychain. Validation requires a non-empty password of
  at least 8 characters and a match.

While locked, the navigator's project and connection sections are
disabled with an "Inventory locked" note. Quick connect, the
authentication section, and SSH config rows remain usable because they do
not need the inventory.

The dialogs reuse the existing `Modal` pattern from `prompt_dialog` and
the `text_input_password` / `button` widgets.

### Creation dialogs (DataGrip style)

Project and connection creation leaves the navigator's inline forms for
centered modal dialogs, following the DataGrip data-source dialog. The
store model does not change: the dialog's structured fields are composed
into the existing `Connection.target` string on save.

**Connection dialog** (New connection / Edit connection):

- Fields: Name; Host; Port; User; Authentication combo (Auto, Public
  key, Password, Keyboard-interactive) with conditional Private key path
  and Certificate path fields for public key.
- Right-aligned Cancel / Save buttons; Enter submits; validation errors
  render inline in alert color. Name and Host are required; a
  certificate path requires a key path, the same rules the store
  enforces; a non-numeric Port blocks Save with an inline error.
- Save composes the target: a `user@` prefix when User is set and a
  `:port` suffix when Port is set, so blank fields defer to SSH config
  defaults. The composed value is validated by the store as today.
- Edit decomposes the saved target with the `rovik-ssh` target grammar
  (bracketed IPv6 included). A bare SSH config alias appears as Host with
  User and Port blank; saving it back round-trips.
- The dialog prefills authentication from the navigator's current
  authentication selection, as the inline form did.
- Passwords are never part of the dialog; password-mode connections keep
  prompting on connect.
- No Test Connection button in this iteration; it can be added later
  without changing the store model.

**Project dialog** (New project): a Name field with Cancel / Create.
Project rename keeps its existing inline form in this iteration.

Dialog state lives in `NavigatorState` next to the current forms, and the
dialogs render with the same `Modal` pattern as the prompt dialog. The
inline connection create/edit form is removed so each action has one
path; `ProjectForm` remains only for the inline rename flow.

### Dependencies

Added to `rovik-store`:

- `aes-gcm` — AES-256-GCM authenticated encryption. Already a transitive
  dependency via `russh`; promoted to a direct dependency.
- `argon2` — Argon2id key derivation. Already transitive; promoted.
- `keyring` — OS keychain access. New. Features: `apple-native`,
  `windows-native`, `sync-secret-service`, `crypto-rust`. The
  `sync-secret-service` feature requires libdbus at build time; if that
  is a problem on a target, the `vendored` feature can statically link
  libdbus, or the password fallback covers the gap.
- `zeroize` — clear key material from memory. Already transitive;
  promoted.
- `getrandom` — OS randomness for keys, nonces, and salts. Already
  transitive via `aes-gcm`; promoted.
- `base64` — encode nonce, salt, and ciphertext in the JSON envelope.
  New. The `data-encoding` workspace dependency could serve this, but
  `base64` is the idiomatic choice for the `keyring` crate's binary
  secrets and is already a transitive dep.

Each addition is recorded in `docs/ARCHITECTURE.md` with its rationale
per the dependency rule.

### Testing

- Encryption round-trip: encrypt → decrypt → same `Inventory`.
- Argon2id derivation: deterministic with the same password + salt;
  different salt → different key.
- Wrong password → authentication error; no partial inventory.
- Tampered ciphertext or nonce → authentication error (GCM tag
  mismatch).
- Keychain mock (the `keyring` crate ships a mock backend for tests):
  keychain mode round-trip and password-mode fallback when the mock is
  configured to fail. CI runners never touch a real keychain.
- Migration: plaintext file → encrypted file; plaintext is gone after
  migration; migration failure leaves the plaintext intact.
- Permissions: `0600` on Unix after write (`#[cfg(unix)]` test).
- GUI dialog state: password entry, confirmation mismatch, error display,
  retry — tested as pure state transitions without a window.
- Creation dialogs: target composition and decomposition round-trips,
  validation errors, and prefill — tested as pure state without a window.

## What's left to the builder

- Exact `keyring` feature flags per platform and whether to use
  `vendored` for libdbus or document the system-library requirement.
- How the creation dialogs reuse or replace the existing
  `ProjectForm`/`ConnectionForm` state in `NavigatorState`, and whether
  target decomposition reuses `rovik-ssh`'s target grammar.

Resolved during the design review: the unlocked key lives in a separate
`UnlockedStore` session handle wrapped in `Zeroizing` (never `Clone`,
never `Debug`); `KeychainUnavailable` carries a plain display string;
dialogs reuse the `prompt_dialog` `Modal` pattern.