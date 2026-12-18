---
name: rust-engineering
description: >
  Enforces idiomatic Rust ownership, safe async tokio concurrency, explicit typed error
  handling, clean module boundaries, and cargo verification gates. Pairs with
  brainstorming (pre-code design) and antislop (scope discipline and no bloat).
---

# Rust Engineering Skill

## Pairing Contract with `brainstorming` & `antislop`
- **Before coding (`brainstorming`):** Confirm requirements, public APIs/types, state transitions, failure modes, and crate/module boundaries. Do not write implementation code until scope and invariants are clear.
- **During implementation (`antislop`):** Write only what is asked. No speculative abstractions, wrapper layers, unused dependencies, or unrelated edits to existing code.
- **Before finishing (this skill):** Every modified crate must pass the **Verification Gates** below, and every non-obvious trade-off or deviation must be stated concisely.

---

## 1. Ownership, Borrowing & Lifetimes
- **Default to borrowing:** Pass `&T` for read access and `&mut T` for scoped mutation. Move values when transferring ownership.
- **No reflex `.clone()`:** Never use `.clone()` just to silence the borrow checker. If cloning is needed, make ownership intentional (e.g., `Arc<T>` across shared tasks or explicit copy for value semantics) and keep clones localized.
- **Avoid lifetime sprawl:** Prefer owned types or borrowed slices (`&str`, `&[T]`, `Cow<'_, str>`) in structs unless a short-lived borrow clearly simplifies a hot path or parser/view type.
- **Minimize `unsafe`:** Avoid `unsafe` unless interfacing with FFI, low-level hardware/OS primitives, or a benchmark-proven hot spot with no safe alternative. Every `unsafe` block **must** include a `// SAFETY:` comment proving every invariant required by the underlying operation.

---

## 2. Async & `tokio` Discipline
- **Never hold guards across `.await`:** Drop `std::sync::MutexGuard` or `RwLockReadGuard`/`RwLockWriteGuard` before any `.await`. Prefer `tokio::sync` primitives only when async waiting is actually required, or isolate synchronous state behind a dedicated task/channel.
- **No blocking on worker threads:** Never call blocking I/O, heavy CPU loops, or `std::thread::sleep` inside `async fn` tasks. Use `tokio::task::spawn_blocking` for blocking/CPU work or bounded channels (`tokio::sync::mpsc`) with explicit capacity for backpressure.
- **Task lifetimes & cancellation:** Ensure spawned tasks (`tokio::spawn`) only capture `'static + Send` data (such as `Arc` handles or owned messages) and handle task cancellation / `select!` branches cleanly without leaking resources or panicking on drop.
- **Timeouts on external I/O:** Wrap network, database, or queue calls with explicit timeouts or cancellation propagation where hanging requests could stall workers.

---

## 3. Error Handling & Domain Boundaries
- **Ban `.unwrap()` and `.expect()` in production paths:** Never use `.unwrap()` or `.expect()` in library code, request handlers, domain logic, or background workers. Reserve them for tests or truly infallible invariants where a brief justification is obvious.
- **Typed errors at boundaries:** Define explicit error enums (using `thiserror` or hand-written `std::error::Error` + `Display` + `From`) for domain/module/crate boundaries so callers can match or map failure categories predictably.
- **Contextual propagation:** Use `?` to propagate errors cleanly rather than swallowing them or logging-and-ignoring. Attach context at layer transitions (e.g., storage, serialization, transport) so root causes stay traceable.
- **Separate domain from infrastructure:** Keep business rules and core types free of HTTP/framework, SQL/ORM, or broker types; adapt external inputs/outputs at boundary modules.

---

## 4. Cargo Verification Gates (Required Before Completion)
Run these checks in the affected workspace or crate before reporting completion:

1. **Compile & lint:**
   ```bash
   cargo check --workspace --all-targets
   cargo clippy --workspace --all-targets -- -D warnings
   ```
2. **Test:**
   ```bash
   cargo test --workspace
   ```
3. **Format:**
   ```bash
   cargo fmt --all -- --check
   ```

These gates match `make ci` and the GitHub Actions workflow, so a local
pass means CI passes.
