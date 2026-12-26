// SPDX-License-Identifier: AGPL-3.0-or-later
//! The log format: short and coloured for a terminal, full and plain for files, pipes and
//! service managers.

use std::fmt::{self, Write};
use std::io::{self, IsTerminal};
use std::sync::{Mutex, PoisonError};

use nu_ansi_term::{Color, Style};
use time::format_description::FormatItem;
use time::macros::format_description;
use time::{Date, OffsetDateTime, UtcOffset};
use tracing::field::{Field, Visit};
use tracing::{Event, Level, Subscriber};
use tracing_log::NormalizeEvent;
use tracing_subscriber::fmt::format::Writer;
use tracing_subscriber::fmt::{FmtContext, FormatEvent, FormatFields, FormattedFields};
use tracing_subscriber::registry::LookupSpan;

/// Events with this target are the header a terminal shows at the start, as `label: value (note)`.
pub const STARTUP: &str = "cobia::startup";

const CLOCK: &[FormatItem] = format_description!("[hour]:[minute]:[second]");
const DATE: &[FormatItem] = format_description!("[year]-[month]-[day]");
const FULL: &[FormatItem] = format_description!(
    "[year]-[month]-[day] [hour]:[minute]:[second].[subsecond digits:3] [offset_hour sign:mandatory]:[offset_minute]"
);

/// Where a message starts in a terminal: the clock, the level and the area.
const INDENT: usize = 29;

pub fn now() -> OffsetDateTime {
    let now = OffsetDateTime::now_utc();
    now.to_offset(UtcOffset::local_offset_at(now).unwrap_or(UtcOffset::UTC))
}

/// Whether to colour what goes to stderr.
pub fn stderr_colors() -> bool {
    io::stderr().is_terminal() && std::env::var_os("NO_COLOR").is_none_or(|v| v.is_empty()) && console_has_colors()
}

#[cfg(windows)]
fn console_has_colors() -> bool {
    nu_ansi_term::enable_ansi_support().is_ok()
}

#[cfg(not(windows))]
fn console_has_colors() -> bool {
    true
}

pub enum Format {
    Terminal(Mutex<Progress>),
    Full,
}

/// What a terminal has been shown so far.
pub struct Progress {
    date: Date,
    header: bool,
}

impl Format {
    pub fn terminal() -> Self {
        Self::Terminal(Mutex::new(Progress { date: now().date(), header: false }))
    }

    pub fn stderr() -> Self {
        if io::stderr().is_terminal() { Self::terminal() } else { Self::Full }
    }
}

impl<S, N> FormatEvent<S, N> for Format
where
    S: Subscriber + for<'a> LookupSpan<'a>,
    N: for<'a> FormatFields<'a> + 'static,
{
    fn format_event(&self, ctx: &FmtContext<'_, S, N>, mut out: Writer<'_>, event: &Event<'_>) -> fmt::Result {
        let normalized = event.normalized_metadata();
        let meta = normalized.as_ref().unwrap_or_else(|| event.metadata());
        let mut fields = Fields::default();
        event.record(&mut fields);

        match self {
            Self::Terminal(progress) => {
                let text = fields.text(meta.target(), false);
                let mut progress = progress.lock().unwrap_or_else(PoisonError::into_inner);
                write_terminal(&mut out, &mut progress, now(), meta.level(), meta.target(), &text)
            },
            Self::Full => {
                let mut spans = String::new();

                for span in ctx.event_scope().into_iter().flat_map(|scope| scope.from_root()) {
                    spans.push_str(span.name());

                    if let Some(fields) = span.extensions().get::<FormattedFields<N>>()
                        && !fields.is_empty()
                    {
                        write!(spans, "{{{fields}}}")?;
                    }

                    spans.push_str(": ");
                }

                let text = format!("{spans}{}", fields.text(meta.target(), true));
                write_full(&mut out, now(), meta.level(), meta.target(), &text)
            },
        }
    }
}

fn write_terminal(
    out: &mut Writer<'_>,
    progress: &mut Progress,
    now: OffsetDateTime,
    level: &Level,
    target: &str,
    text: &str,
) -> fmt::Result {
    let colors = out.has_ansi_escapes();
    let paint = |style: Style, text: &str| if colors { style.paint(text).to_string() } else { text.to_string() };
    let dim = Style::new().dimmed();

    if target == STARTUP {
        if !progress.header {
            progress.header = true;
            writeln!(out)?;
        }

        let Some((label, value)) = text.split_once(": ") else {
            return writeln!(out, "  {}", paint(Style::new().bold(), text));
        };

        return match value.rsplit_once(" (") {
            Some((value, note)) if note.ends_with(')') => {
                writeln!(out, "  {}{value} {}", paint(dim, &format!("{label:<10}")), paint(dim, &format!("({note}")))
            },
            _ => writeln!(out, "  {}{value}", paint(dim, &format!("{label:<10}"))),
        };
    }

    if progress.header {
        progress.header = false;
        writeln!(out)?;
    }

    if progress.date != now.date() {
        progress.date = now.date();
        writeln!(out, "{}", paint(dim, &format!("── {} ──", now.format(DATE).map_err(|_| fmt::Error)?)))?;
    }

    let (name, name_style, text_style) = match *level {
        Level::ERROR => ("error", Color::Red.bold(), Color::Red.normal()),
        Level::WARN => ("warn", Color::Yellow.bold(), Color::Yellow.normal()),
        Level::INFO => ("info", Color::Green.normal(), Style::new()),
        Level::DEBUG => ("debug", dim, dim),
        Level::TRACE => ("trace", dim, dim),
    };

    write!(
        out,
        "{}  {}  {}  ",
        paint(dim, &now.format(CLOCK).map_err(|_| fmt::Error)?),
        paint(name_style, &format!("{name:<5}")),
        paint(Color::Cyan.normal(), &format!("{:<10}", area(target))),
    )?;

    write_lines(out, text, INDENT, |line| paint(text_style, line))
}

fn write_full(out: &mut Writer<'_>, now: OffsetDateTime, level: &Level, target: &str, text: &str) -> fmt::Result {
    write!(out, "{}  {level:<5}  {target}  ", now.format(FULL).map_err(|_| fmt::Error)?)?;
    write_lines(out, text, 4, str::to_string)
}

/// Indents every line after the first, so text from outside can't pass for an entry of its own.
fn write_lines(out: &mut Writer<'_>, text: &str, indent: usize, paint: impl Fn(&str) -> String) -> fmt::Result {
    for (i, line) in text.trim_end().split('\n').enumerate() {
        if i > 0 {
            write!(out, "\n{:indent$}", "")?;
        }

        out.write_str(&paint(line))?;
    }

    writeln!(out)
}

/// The part of the app a target belongs to: `cobia::library::music` is `library`.
fn area(target: &str) -> &str {
    let mut path = target.split("::");
    let krate = path.next().unwrap_or_default();

    let module = match (krate, path.next()) {
        ("sqlx", _) => return "database",
        ("cobia", None) => return "server",
        ("cobia_desktop", None) => return "app",
        ("cobia", Some("api")) => path.next().unwrap_or("api"),
        ("cobia" | "cobia_desktop", Some(module)) => module,
        _ => return krate,
    };

    match module {
        "db" => "database",
        "error" => "server",
        "extension" | "extension_admin" | "extension_ui" => "extensions",
        module => module,
    }
}

#[derive(Default)]
struct Fields {
    message: String,
    rest: Vec<(&'static str, String)>,
}

impl Fields {
    fn text(&self, target: &str, full: bool) -> String {
        if target == "sqlx::query"
            && let Some(text) = self.slow_statement(full)
        {
            return text;
        }

        let mut text = self.message.clone();

        for (name, value) in &self.rest {
            if !text.is_empty() {
                text.push(' ');
            }

            text.push_str(name);
            text.push('=');
            text.push_str(value);
        }

        text
    }

    fn slow_statement(&self, full: bool) -> Option<String> {
        let get = |name| self.rest.iter().find(|(n, _)| *n == name).map(|(_, value)| value.as_str());
        get("slow_threshold")?;
        let seconds: f64 = get("elapsed_secs")?.parse().ok()?;
        let summary = get("summary")?;

        if !full {
            return Some(format!("slow statement ({seconds:.1}s): {summary}"));
        }

        let sql = get("db.statement").filter(|sql| !sql.is_empty()).unwrap_or(summary);
        let sql = sql.split_whitespace().collect::<Vec<_>>().join(" ");
        Some(format!(
            "slow statement ({seconds:.1}s, {} rows affected, {} returned): {sql}",
            get("rows_affected")?,
            get("rows_returned")?
        ))
    }

    fn push(&mut self, field: &Field, value: String) {
        match field.name() {
            "message" => self.message = value,
            name if name.starts_with("log.") => {},
            name => self.rest.push((name.strip_prefix("r#").unwrap_or(name), value)),
        }
    }
}

impl Visit for Fields {
    fn record_str(&mut self, field: &Field, value: &str) {
        match field.name() {
            "message" | "summary" | "db.statement" => self.push(field, escape(value)),
            _ => self.record_debug(field, &value),
        }
    }

    fn record_error(&mut self, field: &Field, value: &(dyn std::error::Error + 'static)) {
        let mut text = value.to_string();
        let mut source = value.source();

        while let Some(error) = source {
            let _ = write!(text, ": {error}");
            source = error.source();
        }

        self.push(field, escape(&text));
    }

    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        self.push(field, escape(&format!("{value:?}")));
    }
}

/// Control characters could drive the terminal, and logs hold names people chose.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());

    for c in text.chars() {
        if c.is_control() && c != '\n' && c != '\t' {
            out.extend(c.escape_default());
        } else {
            out.push(c);
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use time::macros::datetime;
    use tracing_subscriber::fmt::MakeWriter;

    use super::*;

    const NOW: OffsetDateTime = datetime!(2026-12-13 16:26:08.722 +1);

    fn terminal(progress: &mut Progress, now: OffsetDateTime, level: Level, target: &str, text: &str) -> String {
        let mut out = String::new();
        write_terminal(&mut Writer::new(&mut out), progress, now, &level, target, text).unwrap();
        out
    }

    #[derive(Clone, Default)]
    struct Buffer(Arc<Mutex<Vec<u8>>>);

    impl io::Write for Buffer {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().write(buf)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl<'a> MakeWriter<'a> for Buffer {
        type Writer = Self;

        fn make_writer(&'a self) -> Self {
            self.clone()
        }
    }

    fn capture(format: Format, colors: bool, log: impl FnOnce()) -> String {
        let buffer = Buffer::default();
        let subscriber =
            tracing_subscriber::fmt().with_writer(buffer.clone()).with_ansi(colors).event_format(format).finish();
        tracing::subscriber::with_default(subscriber, log);
        let bytes = buffer.0.lock().unwrap().clone();
        String::from_utf8(bytes).unwrap()
    }

    fn slow_statement() {
        tracing::warn!(
            target: "sqlx::query",
            summary = "UPDATE downloads SET resume …",
            db.statement = "\n\nUPDATE downloads\n  SET resume = ?\n",
            rows_affected = 1,
            rows_returned = 0,
            elapsed_secs = 2.91382,
            slow_threshold = ?std::time::Duration::from_secs(1),
            "slow statement: execution time exceeded alert threshold"
        );
    }

    #[test]
    fn a_terminal_gets_short_lines() {
        let mut progress = Progress { date: NOW.date(), header: false };
        assert_eq!(
            terminal(&mut progress, NOW, Level::INFO, "cobia::library::music", "scanned"),
            "16:26:08  info   library     scanned\n"
        );
    }

    #[test]
    fn files_get_the_full_time_and_target() {
        let mut out = String::new();
        write_full(&mut Writer::new(&mut out), NOW, &Level::INFO, "cobia::library::music", "scanned").unwrap();
        assert_eq!(out, "2026-12-13 16:26:08.722 +01:00  INFO   cobia::library::music  scanned\n");
    }

    #[test]
    fn a_new_day_is_announced_once() {
        let mut progress = Progress { date: NOW.date(), header: false };
        let tomorrow = NOW + time::Duration::days(1);
        let first = terminal(&mut progress, tomorrow, Level::INFO, "cobia", "one");
        assert_eq!(first, "── 2026-12-14 ──\n16:26:08  info   server      one\n");
        assert!(!terminal(&mut progress, tomorrow, Level::INFO, "cobia", "two").contains("──"));
    }

    #[test]
    fn startup_is_a_header() {
        let mut progress = Progress { date: NOW.date(), header: false };
        let mut out = String::new();

        for text in ["Cobia 0.43.1", "config: /etc/cobia.toml (default)", "database: /data/cobia.db"] {
            out += &terminal(&mut progress, NOW, Level::INFO, STARTUP, text);
        }

        out += &terminal(&mut progress, NOW, Level::INFO, "cobia", "ready");
        assert_eq!(
            out,
            "\n  Cobia 0.43.1\n  config    /etc/cobia.toml (default)\n  database  /data/cobia.db\n\n16:26:08  info   server      ready\n"
        );
    }

    #[test]
    fn later_lines_are_indented_under_the_message() {
        let mut progress = Progress { date: NOW.date(), header: false };
        let out = terminal(&mut progress, NOW, Level::ERROR, "cobia", "one\ntwo");
        let (first, second) = out.trim_end().split_once('\n').unwrap();
        assert_eq!(first.find("one"), Some(INDENT));
        assert_eq!(second.find("two"), Some(INDENT));
    }

    #[test]
    fn slow_statements_take_one_line() {
        assert!(
            capture(Format::terminal(), false, slow_statement)
                .ends_with("warn   database    slow statement (2.9s): UPDATE downloads SET resume …\n")
        );
        assert!(capture(Format::Full, false, slow_statement).ends_with(
            "WARN   sqlx::query  slow statement (2.9s, 1 rows affected, 0 returned): UPDATE downloads SET resume = ?\n"
        ));
    }

    #[test]
    fn names_cannot_drive_the_terminal() {
        let out = capture(Format::terminal(), true, || {
            tracing::info!(name = "\u{1b}[31mred", "hello {}\r{}", "\u{1b}[2J", "\u{9b}2J")
        });
        assert!(!out.contains("\u{1b}[2J") && !out.contains("\u{1b}[31m"));
        assert!(!out.contains('\r') && !out.contains('\u{9b}'));
    }

    #[test]
    fn colors_are_only_used_when_asked_for() {
        assert!(capture(Format::terminal(), true, || tracing::warn!("careful")).contains("\u{1b}[33mcareful"));
        assert!(!capture(Format::terminal(), false, || tracing::warn!("careful")).contains('\u{1b}'));
    }

    #[test]
    fn fields_and_spans_are_kept() {
        let out = capture(Format::Full, false, || {
            let _span = tracing::info_span!("request", id = 7).entered();
            tracing::info!(level = "debug", "log level changed");
        });
        assert!(out.ends_with("request{id=7}: log level changed level=\"debug\"\n"));
    }

    #[test]
    fn areas_come_from_the_module() {
        for (target, expected) in [
            ("cobia", "server"),
            ("cobia::api::media", "media"),
            ("cobia::api", "api"),
            ("cobia::extension", "extensions"),
            ("cobia::automation::engine", "automation"),
            ("cobia_desktop::player::tracks", "player"),
            ("cobia_desktop", "app"),
            ("sqlx::query", "database"),
            ("wgpu_hal::vulkan", "wgpu_hal"),
        ] {
            assert_eq!(area(target), expected, "{target}");
        }
    }
}
