use super::bridge::{PendingPrompt, PromptBridge, PromptKind, PromptQueue, PromptReply};
use super::dialog::PromptDialogState;
use eframe::egui;
use rovik_ssh::{AuthPrompt, KeyboardInteractiveChallenge, UnknownHostKey};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

fn auth_prompt(prompt: &str, echo: bool) -> AuthPrompt {
    AuthPrompt {
        prompt: prompt.to_owned(),
        echo,
    }
}

fn password_kind() -> PromptKind {
    PromptKind::Password {
        user: "alice".to_owned(),
        host: "example.test".to_owned(),
    }
}

fn passphrase_kind() -> PromptKind {
    PromptKind::Passphrase {
        path: PathBuf::from("/home/alice/.ssh/id_ed25519"),
    }
}

fn host_key_kind() -> PromptKind {
    PromptKind::HostKey(UnknownHostKey {
        host: "example.test".to_owned(),
        port: 2222,
        algorithm: "ssh-ed25519".to_owned(),
        fingerprint: "SHA256:abcdef".to_owned(),
    })
}

fn kbi_kind(jump: bool) -> PromptKind {
    PromptKind::KeyboardInteractive {
        challenge: KeyboardInteractiveChallenge {
            name: "OTP".to_owned(),
            instructions: "Enter the one-time code".to_owned(),
            prompts: vec![auth_prompt("Code: ", false)],
        },
        jump,
    }
}

fn raw_pending(
    connection_id: u64,
    kind: PromptKind,
) -> (PendingPrompt, mpsc::Receiver<PromptReply>) {
    let (sender, receiver) = mpsc::channel();
    (
        PendingPrompt {
            connection_id,
            kind,
            reply_sender: sender,
        },
        receiver,
    )
}

#[test]
fn bridge_password_prompt_round_trips_through_ui_channel() {
    let (sender, receiver) = mpsc::channel();
    let bridge = PromptBridge::new(sender, 7, egui::Context::default());
    let prompt = bridge.password_prompt();
    let worker = std::thread::spawn(move || prompt("alice", "example.test"));
    let pending = receiver
        .recv_timeout(Duration::from_secs(2))
        .expect("prompt delivered");
    assert_eq!(pending.connection_id, 7);
    match &pending.kind {
        PromptKind::Password { user, host } => {
            assert_eq!(user, "alice");
            assert_eq!(host, "example.test");
        }
        _ => panic!("expected password prompt"),
    }
    pending.reply(PromptReply::Password("hunter2".to_owned()));
    assert_eq!(worker.join().expect("worker").expect("reply"), "hunter2");
}

#[test]
fn bridge_passphrase_and_keyboard_interactive_round_trip() {
    let (sender, receiver) = mpsc::channel();
    let bridge = PromptBridge::new(sender, 3, egui::Context::default());

    let passphrase = bridge.passphrase_prompt();
    let worker = std::thread::spawn(move || passphrase(Path::new("/home/alice/.ssh/id_ed25519")));
    let pending = receiver
        .recv_timeout(Duration::from_secs(2))
        .expect("prompt");
    match &pending.kind {
        PromptKind::Passphrase { path } => {
            assert_eq!(path, Path::new("/home/alice/.ssh/id_ed25519"));
        }
        _ => panic!("expected passphrase prompt"),
    }
    pending.reply(PromptReply::Password("key-secret".to_owned()));
    assert_eq!(worker.join().expect("worker").expect("reply"), "key-secret");

    let kbi = bridge.keyboard_interactive_handler(true);
    let challenge = KeyboardInteractiveChallenge {
        name: "OTP".to_owned(),
        instructions: String::new(),
        prompts: vec![auth_prompt("Code: ", false)],
    };
    let worker = std::thread::spawn(move || kbi(&challenge));
    let pending = receiver
        .recv_timeout(Duration::from_secs(2))
        .expect("prompt");
    match &pending.kind {
        PromptKind::KeyboardInteractive {
            challenge, jump, ..
        } => {
            assert!(*jump);
            assert_eq!(challenge.prompts.len(), 1);
        }
        _ => panic!("expected keyboard-interactive prompt"),
    }
    pending.reply(PromptReply::Answers(vec!["123456".to_owned()]));
    assert_eq!(
        worker.join().expect("worker").expect("reply"),
        vec!["123456".to_owned()]
    );
}

#[test]
fn cancelled_text_prompts_fail_with_interrupted_and_host_keys_reject() {
    let (sender, receiver) = mpsc::channel();
    let bridge = PromptBridge::new(sender, 1, egui::Context::default());

    let prompt = bridge.password_prompt();
    let worker = std::thread::spawn(move || prompt("alice", "example.test"));
    let pending = receiver
        .recv_timeout(Duration::from_secs(2))
        .expect("prompt");
    pending.cancel();
    let error = worker.join().expect("worker").expect_err("cancelled");
    assert_eq!(error.kind(), io::ErrorKind::Interrupted);

    let handler = bridge.host_key_confirmation_handler();
    let key = UnknownHostKey {
        host: "example.test".to_owned(),
        port: 22,
        algorithm: "ssh-ed25519".to_owned(),
        fingerprint: "SHA256:abcdef".to_owned(),
    };
    let worker = std::thread::spawn(move || handler(&key));
    let pending = receiver
        .recv_timeout(Duration::from_secs(2))
        .expect("prompt");
    assert!(matches!(pending.kind, PromptKind::HostKey(_)));
    pending.cancel();
    assert!(!worker.join().expect("worker").expect("reply"));
}

#[test]
fn host_key_confirmation_accepts_trust_and_rejects_disconnect() {
    let (sender, receiver) = mpsc::channel();
    let bridge = PromptBridge::new(sender, 1, egui::Context::default());
    let key = UnknownHostKey {
        host: "example.test".to_owned(),
        port: 22,
        algorithm: "ssh-ed25519".to_owned(),
        fingerprint: "SHA256:abcdef".to_owned(),
    };

    let handler = bridge.host_key_confirmation_handler();
    let key_for_worker = key.clone();
    let worker = std::thread::spawn(move || handler(&key_for_worker));
    let pending = receiver
        .recv_timeout(Duration::from_secs(2))
        .expect("prompt");
    pending.reply(PromptReply::HostKeyDecision(true));
    assert!(worker.join().expect("worker").expect("reply"));

    let handler = bridge.host_key_confirmation_handler();
    let worker = std::thread::spawn(move || handler(&key));
    let pending = receiver
        .recv_timeout(Duration::from_secs(2))
        .expect("prompt");
    drop(pending);
    assert!(!worker.join().expect("worker").expect("reply"));
}

#[test]
fn disconnected_prompt_channel_fails_text_prompts() {
    let (sender, receiver) = mpsc::channel();
    let bridge = PromptBridge::new(sender, 1, egui::Context::default());
    let prompt = bridge.password_prompt();
    let worker = std::thread::spawn(move || prompt("alice", "example.test"));
    let pending = receiver
        .recv_timeout(Duration::from_secs(2))
        .expect("prompt");
    drop(pending);
    let error = worker.join().expect("worker").expect_err("disconnected");
    assert_eq!(error.kind(), io::ErrorKind::Interrupted);

    drop(receiver);
    let prompt = bridge.password_prompt();
    let error = prompt("alice", "example.test").expect_err("closed channel");
    assert_eq!(error.kind(), io::ErrorKind::Interrupted);
}

#[test]
fn prompt_queue_cancels_only_prompts_owned_by_connection() {
    let (first, first_rx) = raw_pending(1, password_kind());
    let (second, second_rx) = raw_pending(2, host_key_kind());
    let (third, third_rx) = raw_pending(1, passphrase_kind());
    let mut queue = PromptQueue::default();
    queue.push(first);
    queue.push(second);
    queue.push(third);

    queue.cancel_connection(1);
    assert_eq!(
        first_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("first"),
        PromptReply::Cancelled
    );
    assert_eq!(
        third_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("third"),
        PromptReply::Cancelled
    );
    assert!(second_rx.try_recv().is_err());

    let kept = queue.pop().expect("second prompt kept");
    assert!(kept.belongs_to(2));
    kept.reply(PromptReply::HostKeyDecision(true));
    assert_eq!(
        second_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("second"),
        PromptReply::HostKeyDecision(true)
    );
    assert!(queue.pop().is_none());
}

#[test]
fn prompt_queue_cancel_all_clears_queue_and_cancels_by_kind() {
    let (text, text_rx) = raw_pending(5, password_kind());
    let (host, host_rx) = raw_pending(5, host_key_kind());
    let mut queue = PromptQueue::default();
    queue.push(text);
    queue.push(host);
    queue.cancel_all();
    assert_eq!(
        text_rx.recv_timeout(Duration::from_secs(2)).expect("text"),
        PromptReply::Cancelled
    );
    assert_eq!(
        host_rx.recv_timeout(Duration::from_secs(2)).expect("host"),
        PromptReply::HostKeyDecision(false)
    );
    assert!(queue.pop().is_none());
}

#[test]
fn dialog_state_initializes_secret_answers_and_focus() {
    let (pending, _rx) = raw_pending(1, kbi_kind(false));
    let state = PromptDialogState::new(pending);
    assert_eq!(state.answers.len(), 1);
    assert!(state.secret.is_empty());
    assert!(!state.focus_requested);

    let (pending, _rx) = raw_pending(2, password_kind());
    let state = PromptDialogState::new(pending);
    assert!(state.answers.is_empty());
}
