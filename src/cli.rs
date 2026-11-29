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
    let listing;
    let text = if args.list_skills {
        listing = format_listing(SKILLS);
        &listing
    } else {
        let name = args.print_skill.as_deref()?;
        match find(name) {
            Some(skill) => skill.text,
            None => {
                let _ = writeln!(
                    io::stderr(),
                    "error: unknown skill '{name}'; available skills: {}",
                    available_names()
                );
                return Some(2);
            }
        }
    };
    Some(write_text(
        &mut io::stdout().lock(),
        &mut io::stderr().lock(),
        text,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::ErrorKind;

    struct FailingWriter {
        kind: ErrorKind,
        on_flush: bool,
    }

    impl FailingWriter {
        fn on_write(kind: ErrorKind) -> Self {
            Self {
                kind,
                on_flush: false,
            }
        }

        fn on_flush(kind: ErrorKind) -> Self {
            Self {
                kind,
                on_flush: true,
            }
        }
    }

    impl Write for FailingWriter {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            if self.on_flush {
                Ok(bytes.len())
            } else {
                Err(self.kind.into())
            }
        }
        fn flush(&mut self) -> std::io::Result<()> {
            if self.on_flush {
                Err(self.kind.into())
            } else {
                Ok(())
            }
        }
    }

    /// Runs `write_text` against `out` and returns the exit code and stderr text.
    fn write_with(mut out: impl Write) -> (i32, String) {
        let mut err = Vec::new();
        let code = write_text(&mut out, &mut err, "x");
        (code, String::from_utf8(err).unwrap())
    }

    fn assert_reports_write_error(out: impl Write) {
        let (code, err) = write_with(out);
        assert_eq!(code, 1);
        assert!(
            err.starts_with("error: failed to write to stdout: "),
            "{err}"
        );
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
        assert_eq!(
            write_with(FailingWriter::on_write(ErrorKind::BrokenPipe)),
            (0, String::new())
        );
    }

    #[test]
    fn write_text_reports_other_errors() {
        assert_reports_write_error(FailingWriter::on_write(ErrorKind::PermissionDenied));
    }

    #[test]
    fn write_text_handles_flush_errors() {
        assert_reports_write_error(FailingWriter::on_flush(ErrorKind::PermissionDenied));
        assert_eq!(
            write_with(FailingWriter::on_flush(ErrorKind::BrokenPipe)),
            (0, String::new())
        );
    }
}
