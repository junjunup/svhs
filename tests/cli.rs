//! Plays real tapes in a real shell.
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Dir {
        let p = std::env::temp_dir().join(format!("svhs-test-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&p).unwrap();
        Dir(p)
    }
    fn write(&self, name: &str, text: &str) {
        std::fs::write(self.0.join(name), text).unwrap();
    }
    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.0.join(name)).unwrap()
    }
    fn svhs(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_svhs")).args(args).current_dir(&self.0).output().unwrap()
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn ok(o: &Output) {
    assert!(
        o.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
}

#[test]
fn plays_a_tape() {
    let d = Dir::new("play");
    d.write(
        "a.tape",
        "Output a.gif\nOutput out/a.txt\nOutput a.cast\nType@10ms 'echo \"<$((6*7))>\"'\nEnter\nWait\n",
    );
    let o = d.svhs(&["a.tape"]);
    ok(&o);
    assert!(String::from_utf8_lossy(&o.stderr).contains("a.gif is written as a.svg"));
    let svg = d.read("a.svg");
    assert!(svg.starts_with("<svg ") && svg.ends_with("</svg>\n"));
    assert!(svg.contains(">&lt;42&gt;</text>"), "{svg}");
    assert!(svg.contains("@font-face"));
    assert!(d.read("out/a.txt").contains("<42>"));

    // The asciicast it wrote can be converted in turn.
    ok(&d.svhs(&["a.cast", "-o", "b.svg"]));
    assert!(d.read("b.svg").contains("&lt;42&gt;"));
}

#[test]
fn check_notices_changed_output() {
    let d = Dir::new("check");
    d.write("msg", "first");
    d.write("c.tape", "Output c.svg\nType@5ms 'cat msg; echo'\nEnter\nWait\n");
    ok(&d.svhs(&["c.tape"]));
    let o = d.svhs(&["check", "c.tape"]);
    ok(&o);
    assert_eq!(String::from_utf8_lossy(&o.stdout), "ok    c.svg\n");

    d.write("msg", "second");
    let o = d.svhs(&["check", "c.tape"]);
    assert_eq!(o.status.code(), Some(1));
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(out.contains("-first") && out.contains("+second"), "{out}");
    ok(&d.svhs(&["check", "c.tape", "--ignore", "first|second"]));

    d.write("new.tape", "Type@5ms 'echo'\nEnter\nWait\n");
    let o = d.svhs(&["check", "new.tape", "c.tape", "--ignore", "first|second"]);
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(String::from_utf8_lossy(&o.stdout), "missing new.svg\nok    c.svg\n");
}

#[test]
fn check_does_not_depend_on_how_fast_output_arrives() {
    let d = Dir::new("pace");
    d.write("run.sh", "echo one; sleep ${PAUSE:-0}; echo two\n");
    let tape = |pause: &str| {
        format!(
            "Output p.svg\nEnv PAUSE '{pause}'\nSet TypingSpeed 5ms\nType 'sh run.sh'\nEnter\n\
             Wait+Screen /one/\nWait\nSleep 300ms\nType 'sh run.sh'\nEnter\nWait+Screen /two\\n(.*\\n)*two/\nType 'x'\n"
        )
    };
    d.write("p.tape", &tape("0"));
    ok(&d.svhs(&["p.tape"]));
    d.write("p.tape", &tape("0.2"));
    let o = d.svhs(&["check", "p.tape"]);
    assert_eq!(String::from_utf8_lossy(&o.stdout), "ok    p.svg\n");
}

#[test]
fn hidden_parts_are_left_out() {
    let d = Dir::new("hide");
    d.write(
        "h.tape",
        "Output h.svg\nHide\nType@5ms 'X=secret; clear'\nEnter\nSleep 300ms\nShow\nType@5ms 'echo ${#X}'\nEnter\nWait\n",
    );
    ok(&d.svhs(&["h.tape"]));
    let svg = d.read("h.svg");
    assert!(!svg.contains("secret"));
    assert!(svg.contains(">6</text>"));
}

#[test]
fn a_wait_that_never_matches_fails_and_shows_the_screen() {
    let d = Dir::new("wait");
    d.write("w.tape", "Output w.svg\nType@5ms 'echo here'\nEnter\nWait+Screen@300ms /never/\n");
    let o = d.svhs(&["w.tape"]);
    assert_eq!(o.status.code(), Some(2));
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("line 4") && err.contains("/never/") && err.contains("here"), "{err}");
    assert!(!Path::new(&d.0.join("w.svg")).exists());
}

#[test]
fn programs_get_answers_from_the_terminal() {
    let d = Dir::new("query");
    // Asks where the cursor is and prints the reply without its escape.
    d.write("q.sh", "printf 'ab\\033[6n'\nIFS= read -rsd R pos\necho \" at ${pos#*[}\"\n");
    d.write("q.tape", "Output q.txt\nType@5ms 'bash q.sh'\nEnter\nWait+Screen /at /\n");
    ok(&d.svhs(&["q.tape"]));
    assert!(d.read("q.txt").contains("ab at 2;3"), "{}", d.read("q.txt"));
}

#[test]
fn mistakes_are_reported_with_line_numbers() {
    let d = Dir::new("mistakes");
    d.write("m.tape", "Enter\nBogus\n");
    let o = d.svhs(&["validate", "m.tape"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&o.stdout).contains("line 2: unknown command Bogus"));
    let o = d.svhs(&["m.tape"]);
    assert_eq!(o.status.code(), Some(2));
}

#[test]
fn the_template_is_a_valid_tape() {
    let d = Dir::new("new");
    ok(&d.svhs(&["new", "n.tape"]));
    ok(&d.svhs(&["validate", "n.tape"]));
    assert_eq!(d.svhs(&["new", "n.tape"]).status.code(), Some(2), "must not overwrite");
}
