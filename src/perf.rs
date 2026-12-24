use std::fs::{File, OpenOptions};
use std::io::{BufWriter, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const FLUSH_INTERVAL_MS: u64 = 5_000;

static ENABLED: OnceLock<bool> = OnceLock::new();
static START: OnceLock<Instant> = OnceLock::new();
static LOG_FILE: OnceLock<Mutex<Option<BufWriter<File>>>> = OnceLock::new();
static LAST_FLUSH_MS: AtomicU64 = AtomicU64::new(0);

struct Counter {
    count: AtomicU64,
    total_us: AtomicU64,
    max_us: AtomicU64,
}

impl Counter {
    const fn new() -> Self {
        Self {
            count: AtomicU64::new(0),
            total_us: AtomicU64::new(0),
            max_us: AtomicU64::new(0),
        }
    }

    #[inline]
    fn add(&self, us: u64) {
        self.count.fetch_add(1, Ordering::Relaxed);
        self.total_us.fetch_add(us, Ordering::Relaxed);
        self.max_us.fetch_max(us, Ordering::Relaxed);
    }

    fn take(&self) -> (u64, u64, u64) {
        let count = self.count.swap(0, Ordering::Relaxed);
        if count == 0 {
            return (0, 0, 0);
        }
        let total = self.total_us.swap(0, Ordering::Relaxed);
        let max = self.max_us.swap(0, Ordering::Relaxed);
        (count, total, max)
    }
}

static REQ_COUNTER: Counter = Counter::new();
static ADBLOCK_COUNTER: Counter = Counter::new();
static BLOCKER_WRITE_COUNTER: Counter = Counter::new();
static ADBLOCK_HANDLER_COUNTER: Counter = Counter::new();
static SAVE_DEBOUNCED_CLONE_COUNTER: Counter = Counter::new();
static SPLIT_RESIZE_COUNTER: Counter = Counter::new();
static LAYOUT_VIEWS_COUNTER: Counter = Counter::new();
static BRING_TO_FRONT_COUNTER: Counter = Counter::new();

#[inline]
fn is_enabled_val(val: Option<&str>) -> bool {
    matches!(val, Some("1"))
}

#[inline]
pub fn enabled() -> bool {
    *ENABLED.get_or_init(|| is_enabled_val(std::env::var("GRIDCADE_PERF").ok().as_deref()))
}

#[inline]
fn elapsed_ms_f64() -> f64 {
    START.get_or_init(Instant::now).elapsed().as_secs_f64() * 1000.0
}

#[inline]
fn elapsed_ms_u64() -> u64 {
    START
        .get_or_init(Instant::now)
        .elapsed()
        .as_millis()
        .min(u64::MAX as u128) as u64
}

fn escape_json(s: &str, out: &mut String) {
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\x08' => out.push_str("\\b"),
            '\x0c' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                use std::fmt::Write;
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
}

fn format_json_line(t_ms: f64, span: &str, dur_us: u64, meta: &str) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(64 + span.len() + meta.len());
    let _ = write!(out, "{{\"t_ms\":{t_ms:.1},\"span\":\"");
    escape_json(span, &mut out);
    let _ = write!(out, "\",\"dur_us\":{dur_us},\"meta\":\"");
    escape_json(meta, &mut out);
    out.push_str("\"}\n");
    out
}

fn write_line(line: &str) {
    let sink = LOG_FILE.get_or_init(|| {
        let writer = std::env::var_os("GRIDCADE_PERF_LOG")
            .filter(|p| !p.is_empty())
            .and_then(|path| OpenOptions::new().create(true).append(true).open(path).ok())
            .map(BufWriter::new);
        Mutex::new(writer)
    });
    if let Ok(mut guard) = sink.lock() {
        if let Some(ref mut w) = *guard {
            let _ = w.write_all(line.as_bytes());
            let _ = w.flush();
        } else {
            let stderr = std::io::stderr();
            let mut handle = stderr.lock();
            let _ = handle.write_all(line.as_bytes());
            let _ = handle.flush();
        }
    }
}

#[inline]
pub fn mark(name: &str, meta: &str) {
    record(name, Duration::ZERO, meta);
}

#[inline]
pub fn record(span: &str, dur: Duration, meta: &str) {
    if !enabled() {
        return;
    }
    let t_ms = elapsed_ms_f64();
    let dur_us = dur.as_micros().min(u64::MAX as u128) as u64;
    let line = format_json_line(t_ms, span, dur_us, meta);
    write_line(&line);
}

#[inline]
pub fn start() -> Option<Instant> {
    if enabled() {
        Some(Instant::now())
    } else {
        None
    }
}

pub struct Span {
    name: &'static str,
    meta: Option<String>,
    start: Option<Instant>,
}

#[inline]
pub fn span(name: &'static str) -> Span {
    let start = if enabled() {
        Some(Instant::now())
    } else {
        None
    };
    Span {
        name,
        meta: None,
        start,
    }
}

#[inline]
pub fn span_with(name: &'static str, meta: &str) -> Span {
    if !enabled() {
        return Span {
            name,
            meta: None,
            start: None,
        };
    }
    Span {
        name,
        meta: if meta.is_empty() {
            None
        } else {
            Some(meta.to_owned())
        },
        start: Some(Instant::now()),
    }
}

impl Drop for Span {
    #[inline]
    fn drop(&mut self) {
        if let Some(start) = self.start {
            record(self.name, start.elapsed(), self.meta.as_deref().unwrap_or(""));
        }
    }
}

pub struct CounterSpan {
    on_done: fn(u64),
    start: Option<Instant>,
    maybe_flush: bool,
}

impl Drop for CounterSpan {
    #[inline]
    fn drop(&mut self) {
        if let Some(start) = self.start {
            let us = start.elapsed().as_micros().min(u64::MAX as u128) as u64;
            (self.on_done)(us);
            if self.maybe_flush {
                maybe_flush_counters();
            }
        }
    }
}

#[inline]
fn counter_span(on_done: fn(u64), maybe_flush: bool) -> CounterSpan {
    CounterSpan {
        on_done,
        start: start(),
        maybe_flush,
    }
}

#[inline]
pub fn inc_req(us: u64) {
    if !enabled() {
        return;
    }
    REQ_COUNTER.add(us);
}

#[inline]
pub fn inc_adblock(us: u64) {
    if !enabled() {
        return;
    }
    ADBLOCK_COUNTER.add(us);
}

#[inline]
pub fn inc_blocker_write(us: u64) {
    if !enabled() {
        return;
    }
    BLOCKER_WRITE_COUNTER.add(us);
}

#[inline]
pub fn inc_adblock_handler(us: u64) {
    if !enabled() {
        return;
    }
    ADBLOCK_HANDLER_COUNTER.add(us);
}

#[inline]
pub fn inc_save_debounced_clone(us: u64) {
    if !enabled() {
        return;
    }
    SAVE_DEBOUNCED_CLONE_COUNTER.add(us);
}

#[inline]
pub fn inc_split_resize(us: u64) {
    if !enabled() {
        return;
    }
    SPLIT_RESIZE_COUNTER.add(us);
}

#[inline]
pub fn inc_layout_views(us: u64) {
    if !enabled() {
        return;
    }
    LAYOUT_VIEWS_COUNTER.add(us);
}

#[inline]
pub fn inc_bring_to_front(us: u64) {
    if !enabled() {
        return;
    }
    BRING_TO_FRONT_COUNTER.add(us);
}

#[inline]
pub fn req_span() -> CounterSpan {
    counter_span(inc_req, true)
}

#[inline]
pub fn adblock_span() -> CounterSpan {
    counter_span(inc_adblock, false)
}

#[inline]
pub fn blocker_write_span() -> CounterSpan {
    counter_span(inc_blocker_write, false)
}

#[inline]
pub fn adblock_handler_span() -> CounterSpan {
    counter_span(inc_adblock_handler, true)
}

#[inline]
pub fn save_debounced_clone_span() -> CounterSpan {
    counter_span(inc_save_debounced_clone, false)
}

#[inline]
pub fn layout_views_span() -> CounterSpan {
    counter_span(inc_layout_views, true)
}

#[inline]
pub fn bring_to_front_span() -> CounterSpan {
    counter_span(inc_bring_to_front, false)
}

#[inline]
pub fn maybe_flush_counters() {
    if !enabled() {
        return;
    }
    let now_ms = elapsed_ms_u64();
    let prev = LAST_FLUSH_MS.load(Ordering::Relaxed);
    let win_ms = now_ms.saturating_sub(prev);
    if win_ms >= FLUSH_INTERVAL_MS
        && LAST_FLUSH_MS
            .compare_exchange(prev, now_ms, Ordering::Relaxed, Ordering::Relaxed)
            .is_ok()
    {
        flush_counters_with_window(win_ms);
    }
}

pub fn flush_counters() {
    if !enabled() {
        return;
    }
    let now_ms = elapsed_ms_u64();
    let prev = LAST_FLUSH_MS.swap(now_ms, Ordering::Relaxed);
    flush_counters_with_window(now_ms.saturating_sub(prev));
}

fn flush_counters_with_window(window_ms: u64) {
    let t_ms = elapsed_ms_f64();
    let secs = window_ms.max(1) as f64 / 1000.0;
    let counters = [
        ("counter.web_resource_req", &REQ_COUNTER),
        ("counter.should_block", &ADBLOCK_COUNTER),
        ("counter.blocker_write", &BLOCKER_WRITE_COUNTER),
        ("counter.adblock_handler", &ADBLOCK_HANDLER_COUNTER),
        ("counter.save_debounced_clone", &SAVE_DEBOUNCED_CLONE_COUNTER),
        ("counter.split_resize", &SPLIT_RESIZE_COUNTER),
        ("counter.layout_views", &LAYOUT_VIEWS_COUNTER),
        ("counter.bring_to_front", &BRING_TO_FRONT_COUNTER),
    ];
    for (name, counter) in counters {
        let (count, total_us, max_us) = counter.take();
        if count > 0 {
            let rate = count as f64 / secs;
            let meta = format!("count={count} max_us={max_us} rate_s={rate:.1}");
            let line = format_json_line(t_ms, name, total_us, &meta);
            write_line(&line);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_by_default_no_output() {
        assert!(!is_enabled_val(None));
        assert!(!is_enabled_val(Some("")));
        assert!(!is_enabled_val(Some("0")));
        assert!(!is_enabled_val(Some("true")));
        assert!(is_enabled_val(Some("1")));

        if std::env::var_os("GRIDCADE_PERF").is_none() {
            assert!(!enabled());
            mark("test.mark", "ignored");
            record("test.record", Duration::from_millis(5), "ignored");
            {
                let _s = span("test.span");
                let _sm = span_with("test.span_with", "meta");
                let _rs = req_span();
                let _ab = adblock_span();
                inc_req(42);
                inc_adblock(17);
            }
            maybe_flush_counters();
            flush_counters();
            assert!(LOG_FILE.get().is_none());
            assert!(START.get().is_none());
        }
    }

    #[test]
    fn json_line_escapes_and_formats() {
        let line = format_json_line(123.4, "startup.load_data", 4567, "a\"b\\c\nd\te\x01");
        assert_eq!(
            line,
            "{\"t_ms\":123.4,\"span\":\"startup.load_data\",\"dur_us\":4567,\"meta\":\"a\\\"b\\\\c\\nd\\te\\u0001\"}\n"
        );
    }
}
