use rovik_ssh::{
    AuthPrompt, HostKeyConfirmationHandler, KeyboardInteractiveChallenge,
    KeyboardInteractiveHandler, PassphrasePrompt, PasswordPrompt, UnknownHostKey,
};
use std::io::{self, Write};
use std::sync::Arc;

pub(crate) fn password_prompt() -> PasswordPrompt {
    Arc::new(|user, host| {
        let mut output = io::stderr().lock();
        write!(output, "{user}@{host}'s password: ")?;
        output.flush()?;
        drop(output);
        rpassword::read_password()
    })
}

pub(crate) fn passphrase_prompt() -> PassphrasePrompt {
    Arc::new(|path| {
        let mut output = io::stderr().lock();
        write!(output, "Enter passphrase for {}: ", path.display())?;
        output.flush()?;
        drop(output);
        rpassword::read_password()
    })
}

pub(crate) fn host_key_confirmation_handler() -> HostKeyConfirmationHandler {
    Arc::new(confirm_unknown_host_key)
}

fn confirm_unknown_host_key(key: &UnknownHostKey) -> io::Result<bool> {
    let mut output = io::stderr().lock();
    write!(output, "{}", confirmation_text(key))?;
    output.flush()?;
    drop(output);

    let mut line = String::new();
    io::stdin().read_line(&mut line)?;
    Ok(is_yes(&line))
}

fn confirmation_text(key: &UnknownHostKey) -> String {
    format!(
        "The authenticity of host '{}:{}' can't be established.\n{} key fingerprint is {}.\nContinue connecting (yes/no)? ",
        key.host, key.port, key.algorithm, key.fingerprint
    )
}

fn is_yes(input: &str) -> bool {
    input.trim().eq_ignore_ascii_case("yes")
}

pub(crate) fn keyboard_interactive_handler(password: Option<String>) -> KeyboardInteractiveHandler {
    Arc::new(move |challenge| answer_challenge(challenge, password.as_deref()))
}

fn answer_challenge(
    challenge: &KeyboardInteractiveChallenge,
    password: Option<&str>,
) -> io::Result<Vec<String>> {
    let mut output = io::stderr().lock();
    let mut read_echo = || {
        let mut line = String::new();
        io::stdin().read_line(&mut line)?;
        Ok(line.trim_end_matches(&['\r', '\n'][..]).to_owned())
    };
    let mut read_hidden = rpassword::read_password;

    answer_challenge_with(
        challenge,
        password,
        &mut output,
        &mut read_echo,
        &mut read_hidden,
    )
}

fn answer_challenge_with(
    challenge: &KeyboardInteractiveChallenge,
    password: Option<&str>,
    output: &mut impl Write,
    mut read_echo: impl FnMut() -> io::Result<String>,
    mut read_hidden: impl FnMut() -> io::Result<String>,
) -> io::Result<Vec<String>> {
    if !challenge.name.is_empty() {
        writeln!(output, "{}", challenge.name)?;
    }
    if !challenge.instructions.is_empty() {
        writeln!(output, "{}", challenge.instructions)?;
    }
    output.flush()?;

    if let (Some(password), [AuthPrompt { echo: false, .. }]) =
        (password, challenge.prompts.as_slice())
    {
        return Ok(vec![password.to_owned()]);
    }

    let mut responses = Vec::with_capacity(challenge.prompts.len());
    for prompt in &challenge.prompts {
        write!(output, "{}", prompt.prompt)?;
        output.flush()?;

        let response = if prompt.echo {
            read_echo()?
        } else {
            read_hidden()?
        };
        responses.push(response);
    }

    Ok(responses)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prompt(text: &str, echo: bool) -> AuthPrompt {
        AuthPrompt {
            prompt: text.to_owned(),
            echo,
        }
    }

    #[test]
    fn confirmation_text_shows_host_port_algorithm_and_fingerprint() {
        let text = confirmation_text(&UnknownHostKey {
            host: String::from("example.com"),
            port: 2222,
            algorithm: String::from("ssh-ed25519"),
            fingerprint: String::from("SHA256:abc123"),
        });

        assert!(text.contains("example.com:2222"));
        assert!(text.contains("ssh-ed25519"));
        assert!(text.contains("SHA256:abc123"));
        assert!(text.contains("(yes/no)"));
    }

    #[test]
    fn only_explicit_yes_confirms_host_key() {
        assert!(is_yes("yes\n"));
        assert!(is_yes(" YES "));
        for input in ["", "y", "no", "yes please", "yess"] {
            assert!(!is_yes(input), "{input:?} must not approve");
        }
    }

    #[test]
    fn uses_password_for_single_hidden_prompt() {
        let mut output = Vec::new();
        let echo_called = std::cell::Cell::new(false);
        let hidden_called = std::cell::Cell::new(false);

        let responses = answer_challenge_with(
            &KeyboardInteractiveChallenge {
                name: String::from("PAM"),
                instructions: String::from("Enter your password"),
                prompts: vec![prompt("Password: ", false)],
            },
            Some("secret"),
            &mut output,
            || {
                echo_called.set(true);
                Ok(String::new())
            },
            || {
                hidden_called.set(true);
                Ok(String::new())
            },
        )
        .expect("challenge answered");

        assert_eq!(responses, vec!["secret"]);
        assert!(!echo_called.get());
        assert!(!hidden_called.get());
        let output = String::from_utf8(output).expect("utf-8 output");
        assert!(output.contains("PAM"));
        assert!(output.contains("Enter your password"));
    }

    #[test]
    fn prompts_for_each_question_in_order() {
        let mut output = Vec::new();
        let mut echo_inputs = ["one-time-code"].into_iter();
        let mut hidden_inputs = ["secret", "pin"].into_iter();

        let responses = answer_challenge_with(
            &KeyboardInteractiveChallenge {
                name: String::new(),
                instructions: String::new(),
                prompts: vec![
                    prompt("Password: ", false),
                    prompt("OTP: ", true),
                    prompt("Pin: ", false),
                ],
            },
            Some("served-password"),
            &mut output,
            || Ok(echo_inputs.next().expect("echo input").to_owned()),
            || Ok(hidden_inputs.next().expect("hidden input").to_owned()),
        )
        .expect("challenge answered");

        assert_eq!(responses, vec!["secret", "one-time-code", "pin"]);
        let output = String::from_utf8(output).expect("utf-8 output");
        assert_eq!(output, "Password: OTP: Pin: ");
    }

    #[test]
    fn does_not_reuse_password_for_echo_prompt() {
        let mut output = Vec::new();
        let mut echo_inputs = ["typed-response"].into_iter();

        let responses = answer_challenge_with(
            &KeyboardInteractiveChallenge {
                name: String::new(),
                instructions: String::new(),
                prompts: vec![prompt("Token: ", true)],
            },
            Some("password"),
            &mut output,
            || Ok(echo_inputs.next().expect("echo input").to_owned()),
            || panic!("hidden reader must not be called"),
        )
        .expect("challenge answered");

        assert_eq!(responses, vec!["typed-response"]);
    }
}
