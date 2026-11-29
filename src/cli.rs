use std::io::{self, ErrorKind, Write};

use crate::startup::LocalArgs;
use sessions_chronicle_core::skills::{SKILLS, available_names, find, format_listing};

pub(crate) fn write_text(out: &mut impl Write, err: &mut impl Write, text: &str) -> i32 {
    match out.write_all(text.as_bytes()).and_then(|()| out.flush()) {
        Ok(()) => 0,
        Err(error) if error.kind() == ErrorKind::BrokenPipe => 0,
        Err(error) => {
            let _ = writeln!(err, "error: failed to write to stdout: {error}");
            1
        }
    }
}

pub(crate) fn run_skill_option(args: &LocalArgs) -> Option<i32> {
    match (args.list_skills, args.print_skill.as_deref()) {
        (true, _) => {
            let mut out = io::stdout().lock();
            let mut err = io::stderr().lock();
            Some(write_text(&mut out, &mut err, &format_listing(SKILLS)))
        }
        (false, Some(name)) => {
            let mut out = io::stdout().lock();
            let mut err = io::stderr().lock();
            Some(match find(name) {
                Some(skill) => write_text(&mut out, &mut err, skill.text),
                None => {
                    let _ = writeln!(
                        err,
                        "error: unknown skill '{name}'; available skills: {}",
                        available_names()
                    );
                    2
                }
            })
        }
        (false, None) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::ErrorKind;

    struct FailingWriter(ErrorKind);

    impl Write for FailingWriter {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(self.0.into())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    struct FlushFailingWriter(ErrorKind);

    impl Write for FlushFailingWriter {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Err(self.0.into())
        }
    }

    #[test]
    fn write_text_writes_bytes_unchanged() {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        assert_eq!(write_text(&mut out, &mut err, "a\nb"), 0);
        assert_eq!(out, b"a\nb");
        assert!(err.is_empty());
    }

    #[test]
    fn write_text_treats_broken_pipe_as_success() {
        let mut err = Vec::new();
        assert_eq!(
            write_text(&mut FailingWriter(ErrorKind::BrokenPipe), &mut err, "x"),
            0
        );
        assert!(err.is_empty());
    }

    #[test]
    fn write_text_reports_other_errors() {
        let mut err = Vec::new();
        assert_eq!(
            write_text(
                &mut FailingWriter(ErrorKind::PermissionDenied),
                &mut err,
                "x"
            ),
            1
        );
        assert!(
            String::from_utf8(err)
                .unwrap()
                .starts_with("error: failed to write to stdout: ")
        );
    }

    #[test]
    fn write_text_handles_flush_errors() {
        let mut err = Vec::new();
        assert_eq!(
            write_text(
                &mut FlushFailingWriter(ErrorKind::PermissionDenied),
                &mut err,
                "x"
            ),
            1
        );
        assert!(
            String::from_utf8(err)
                .unwrap()
                .starts_with("error: failed to write to stdout: ")
        );

        let mut err = Vec::new();
        assert_eq!(
            write_text(
                &mut FlushFailingWriter(ErrorKind::BrokenPipe),
                &mut err,
                "x"
            ),
            0
        );
        assert!(err.is_empty());
    }
}
