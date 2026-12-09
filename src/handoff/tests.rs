// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

use super::*;

// covers: REQ-405
#[test]
fn a_message_holds_only_a_version_a_kind_and_a_safe_token() {
    let token = message::new_token();
    assert!(message::token_ok(&token), "{token}");
    assert_ne!(token, message::new_token());
    let m = Message::new(Kind::Lut, token);
    assert_eq!(Message::parse(&m.bytes()), Some(m.clone()));
    assert_eq!(m.payload_name(), format!("{}.cube", m.token));
    for bad in [
        "../../etc/passwd",
        "0123456789abcde/",
        "0123456789ABCDEF",
        "0123456789abcdef0",
        "",
    ] {
        assert!(!message::token_ok(bad), "{bad}");
        let text = format!(r#"{{"v":1,"kind":"lut","token":"{bad}"}}"#);
        assert_eq!(Message::parse(text.as_bytes()), None);
    }
    let t = "0123456789abcdef";
    for bad in [
        format!(r#"{{"v":2,"kind":"lut","token":"{t}"}}"#),
        format!(r#"{{"v":1,"kind":"run","token":"{t}"}}"#),
        format!(r#"{{"v":1,"kind":"lut","token":"{t}","path":"/x"}}"#),
        format!(
            r#"{{"v":1,"kind":"lut","token":"{t}"}}{}"#,
            " ".repeat(4100)
        ),
    ] {
        assert_eq!(Message::parse(bad.as_bytes()), None, "{bad}");
    }
}

// covers: REQ-403
// covers: REQ-405
#[test]
fn a_send_reaches_an_open_program_and_says_when_there_is_none() {
    let d = tempfile::tempdir().unwrap();
    let (root, programs) = (d.path().join("handoff"), d.path().join("bin"));
    std::fs::create_dir(&programs).unwrap();
    let editor = Link::open(root.clone(), Program::Editor, programs.clone());
    let m = Message::new(Kind::Picture, message::new_token());
    // neither open nor installed: a message naming it, and nothing written
    let e = editor.send(Program::Generator, &m, b"png").unwrap_err();
    assert!(e.contains("LUT generator"), "{e}");
    assert!(!inbox::dir(&root, Program::Generator).exists());

    let generator = Link::open(root.clone(), Program::Generator, programs.clone());
    assert!(lock::is_open(&root, Program::Generator));
    editor.send(Program::Generator, &m, b"png").unwrap();
    let got = generator.receive();
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].0, m);
    assert_eq!(std::fs::read(&got[0].1).unwrap(), b"png");
    assert!(generator.receive().is_empty(), "a message is taken once");
    // a second window of the generator reads nothing
    let second = Link::open(root.clone(), Program::Generator, programs);
    editor.send(Program::Generator, &m, b"png").unwrap();
    assert!(second.receive().is_empty());
    drop(generator);
    assert!(!lock::is_open(&root, Program::Generator));
}

#[test]
fn what_cannot_be_used_in_an_inbox_is_dropped() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().to_path_buf();
    let inbox = inbox::dir(&root, Program::Editor);
    std::fs::create_dir_all(&inbox).unwrap();
    let t = "0123456789abcdef";
    let other = "fedcba9876543210";
    // a message naming another token, one too long, one without its payload
    std::fs::write(
        inbox.join(format!("{t}.json")),
        Message::new(Kind::Lut, other.into()).bytes(),
    )
    .unwrap();
    std::fs::write(inbox.join(format!("{other}.json")), vec![b' '; 5000]).unwrap();
    std::fs::write(
        inbox.join("00000000000000aa.json"),
        Message::new(Kind::Lut, "00000000000000aa".into()).bytes(),
    )
    .unwrap();
    std::fs::write(inbox.join("notes.json"), b"{}").unwrap();
    assert!(inbox::take(&root, Program::Editor).is_empty());
    assert_eq!(std::fs::read_dir(&inbox).unwrap().count(), 1, "notes.json");
    assert!(
        inbox::deliver(
            &root,
            Program::Editor,
            &Message::new(Kind::Lut, "..".into()),
            b""
        )
        .is_err()
    );
    // old files go at the next start, fresh ones stay
    inbox::sweep(&root, Program::Editor, STALE);
    assert_eq!(std::fs::read_dir(&inbox).unwrap().count(), 1);
    inbox::sweep(&root, Program::Editor, Duration::ZERO);
    assert_eq!(std::fs::read_dir(&inbox).unwrap().count(), 0);
}

// covers: REQ-403
// covers: REQ-405
#[cfg(unix)]
#[test]
fn an_installed_program_that_is_not_open_is_started_with_the_message() {
    use std::os::unix::fs::PermissionsExt;
    let d = tempfile::tempdir().unwrap();
    let root = d.path().join("handoff");
    let link = Link::open(root.clone(), Program::Generator, d.path().to_path_buf());
    let out = d.path().join("args.txt");
    let script = d.path().join(Program::Editor.executable());
    std::fs::write(
        &script,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > '{}.tmp'\nmv '{0}.tmp' '{0}'\n",
            out.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    let m = Message::new(Kind::Lut, message::new_token());
    link.send(Program::Editor, &m, b"cube").unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while !out.exists() && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    let message_path = inbox::dir(&root, Program::Editor).join(m.file_name());
    assert_eq!(
        std::fs::read_to_string(&out).unwrap(),
        format!("{START_FLAG}\n{}\n", message_path.display())
    );
}

// covers: REQ-404
#[test]
fn received_luts_are_kept_outside_the_cache() {
    if let (Some(kept), Some(cache)) = (received_root(), default_root()) {
        assert!(kept.ends_with("received"));
        assert!(!kept.starts_with(&cache) && !cache.starts_with(&kept));
    }
    let l = Link::sender("/x/root".into(), Program::Editor, "/p".into());
    assert_eq!(l.received(), Path::new("/x/root/received"));
}
