//! Downloads → Statistics... and Help → Statistics... (#2434): how much, how fast, from where
//! and how reliably MDM downloaded, from its own statistics record (stats.rs), for a period:
//! today, the last 7 or 30 days, this year or all time. The record is read off the window's
//! thread as the window opens; nothing in it leaves the computer. Reset statistics... empties
//! the record (after a question); with the record off (Options → General → Keep download
//! statistics), the window says so and offers to turn it on.

use std::sync::{Arc, Mutex};

use egui::{Pos2, Rect, Ui, pos2};

use crate::dialogs::{Confirm, Outcome, window};
use crate::model;
use crate::stats::{Period, Record, Summary};
use crate::winui::{self, ButtonKind, r};

/// The window's client size.
const SIZE: [f32; 2] = [560.0, 424.0];
/// Rows a list shows at most (By category, By kind).
const ROWS: usize = 7;

/// The record as read, once it is (an error's text when it couldn't be), and how a reset
/// before the read went, when there was one.
#[derive(Clone)]
struct Read {
    record: Result<Record, String>,
    reset: Option<Result<(), String>>,
}

type Loaded = Arc<Mutex<Option<Read>>>;

pub struct StatsWindow {
    period: Period,
    tab: usize,
    loaded: Loaded,
    /// The summary shown, and the period it is for.
    summary: Option<(Period, Summary)>,
    /// Reset statistics...'s question, while it is asked.
    asking: Option<Confirm>,
}

/// Reads the record off the window's thread, after emptying it with `reset`.
fn load(rt: &tokio::runtime::Handle, reset: bool) -> Loaded {
    let loaded: Loaded = Arc::default();
    let into = loaded.clone();
    rt.spawn_blocking(move || {
        let reset = reset.then(|| crate::stats::reset().map_err(|e| e.to_string()));
        if let Some(Err(e)) = &reset {
            tracing::warn!("statistics: the record couldn't be reset: {e}");
        }
        let record = match crate::stats::path() {
            Some(p) => crate::stats::read(&p).map_err(|e| e.to_string()),
            None => Ok(Record::default()),
        };
        if let Ok(r) = &record
            && r.skipped > 0
        {
            tracing::warn!(
                "statistics: {} line(s) of the record couldn't be read",
                r.skipped
            );
        }
        *into.lock().unwrap() = Some(Read { record, reset });
    });
    loaded
}

impl StatsWindow {
    /// Opens on the last 30 days and starts reading the record.
    pub fn open(rt: &tokio::runtime::Handle) -> Self {
        StatsWindow {
            period: Period::Month,
            tab: 0,
            loaded: load(rt, false),
            summary: None,
            asking: None,
        }
    }

    /// Opens on tab `k` (`/show statistics:<k>`, for the pictures).
    pub fn show_tab(&mut self, k: usize) {
        self.tab = k.min(2);
    }

    /// Reset statistics...'s question (`/show statistics:reset`, for the pictures).
    pub fn ask_reset(&mut self) {
        self.asking = Some(Confirm::new(
            // i18n: the title of the question Statistics → Reset statistics... asks
            crate::i18n::mark("Reset statistics"),
            // i18n: Statistics → Reset statistics...: the question before the statistics record is deleted
            crate::i18n::t(
                "Delete every download counted in the statistics, for all periods? This can't be undone. The downloads in the list and their files stay as they are.",
            )
            .to_owned(),
        ));
    }

    /// Empties the record and reads it again (Reset statistics..., or the record turned off
    /// in Options with its statistics deleted): the window then says it was reset.
    pub fn reset(&mut self, rt: &tokio::runtime::Handle) {
        self.loaded = load(rt, true);
        self.summary = None;
    }

    /// `on` is Options → General → Keep download statistics, which Turn on sets.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        rt: &tokio::runtime::Handle,
        on: &mut bool,
    ) -> Outcome<()> {
        if let Some(d) = &mut self.asking {
            match d.show(ctx) {
                Outcome::Open => {}
                Outcome::Closed => self.asking = None,
                Outcome::Done(()) => {
                    self.asking = None;
                    self.reset(rt);
                }
            }
        }
        let asking = self.asking.is_some();
        // i18n: the Statistics window's title (Downloads → Statistics...)
        let title = crate::i18n::t("Statistics");
        window(
            ctx,
            "statistics",
            title,
            SIZE,
            true,
            winui::BG(),
            |ui, o| {
                let p = ui.painter().clone();
                // i18n: Statistics window: label before the period picker
                let label = crate::i18n::t("Period:");
                winui::text(&p, o.x + 12.0, o.y + 21.0, label, winui::TEXT());
                let x = (o.x + 12.0 + winui::text_width(&p, label) + 8.0 - o.x).ceil();
                let labels: Vec<&str> = Period::ALL.iter().map(|p| p.label()).collect();
                let at = Period::ALL
                    .iter()
                    .position(|p| *p == self.period)
                    .unwrap_or(0);
                if let Some(i) = winui::combo_light(
                    ui,
                    r(o, x, 8.0, 160.0, 21.0),
                    &labels,
                    at,
                    true,
                    "stats-period",
                ) {
                    self.period = Period::ALL[i];
                }
                // The record off: said at the right of the period's row, with Turn on.
                if !*on {
                    let [(on_x, on_w)] = winui::buttons_to_right(
                        &p,
                        548.0,
                        0.0,
                        // i18n: Statistics window: a button: turns the statistics record back on (Options → General → Keep download statistics)
                        &[(crate::i18n::mark("Turn on"), 73.0)],
                        160.0,
                    )[..] else {
                        unreachable!("one button")
                    };
                    // i18n: Statistics window, at the right of the period: the statistics record is turned off (Options → General → Keep download statistics), so downloads that end now aren't counted
                    let off = crate::i18n::t("Statistics are off: new downloads aren't counted.");
                    let (rc, cut) = winui::text_right_within(
                        &p,
                        o.x + on_x - 8.0,
                        o.y + 21.0,
                        off,
                        winui::TEXT(),
                        o.x + x + 172.0,
                    );
                    if cut {
                        winui::full_on_hover(ui, rc, "stats-off", off);
                    }
                    if winui::button(
                        ui,
                        r(o, on_x, 8.0, on_w, 21.0),
                        "Turn on",
                        ButtonKind::Normal,
                        false,
                        None,
                    )
                    .clicked()
                    {
                        *on = true;
                    }
                }
                let tabs = [
                    // i18n: Statistics window: the tab with the totals and the chart of data per day
                    crate::i18n::mark("Summary"),
                    // i18n: Statistics window: the tab with data by category, by kind of download and by site
                    crate::i18n::mark("Where from"),
                    // i18n: Statistics window: the tab with finished, failed and cancelled downloads, failure reasons and records
                    crate::i18n::mark("Reliability"),
                ];
                let light: Vec<winui::LightTab> = winui::tab_row(&p, &tabs, 12.0, 548.0, 2.0, 8.0)
                    .into_iter()
                    .zip(tabs.iter())
                    .map(|((x0, x1, _), label)| winui::LightTab {
                        label,
                        sel: (x0 - 2.0, x1 + 2.0),
                        unsel: (x0, x1),
                    })
                    .collect();
                if let Some(i) =
                    winui::tabs_light(ui, o, r(o, 10.0, 38.0, 540.0, 338.0), &light, self.tab)
                {
                    self.tab = i;
                }
                let state = self.loaded.lock().unwrap().clone();
                let reset = state.as_ref().and_then(|r| r.reset.clone());
                let mut any = false;
                match state.map(|r| r.record) {
                    None => {
                        // i18n: Statistics window: while the record is being read
                        let text = crate::i18n::t("Reading the statistics...");
                        winui::text(&p, o.x + 24.0, o.y + 86.0, text, winui::MUTED());
                        ui.ctx()
                            .request_repaint_after(std::time::Duration::from_millis(100));
                    }
                    Some(Err(e)) => {
                        let text = crate::i18n::fmt(
                            // i18n: Statistics window: the record couldn't be read; {error} is the system's reason
                            crate::i18n::t("The statistics couldn't be read: {error}"),
                            &[("error", &e)],
                        );
                        winui::paragraph(
                            &p,
                            o.x + 24.0,
                            o.y + 86.0,
                            &text,
                            winui::TEXT(),
                            o.x + 536.0,
                            13.0,
                        );
                    }
                    Some(Ok(record)) => {
                        any = !record.entries.is_empty() || record.skipped > 0;
                        if self.summary.as_ref().is_none_or(|(p, _)| *p != self.period) {
                            let now = crate::clock::now();
                            self.summary = Some((
                                self.period,
                                Summary::of(&record.entries, self.period, &now),
                            ));
                        }
                        if let Some((_, s)) = &self.summary {
                            match self.tab {
                                0 => summary_page(ui, o, s, self.period),
                                1 => sources_page(ui, o, s),
                                _ => reliability_page(ui, o, s),
                            }
                        }
                        if record.skipped > 0 {
                            let text = crate::i18n::fmt(
                                // i18n: Statistics window: lines of the record that couldn't be read (cut short, edited); {n} is how many
                                crate::i18n::t(
                                    "{n} lines of the record couldn't be read and are left out.",
                                ),
                                &[("n", &crate::i18n::integer(record.skipped as u64))],
                            );
                            winui::text(&p, o.x + 12.0, o.y + 388.0, &text, winui::MUTED());
                        }
                    }
                }
                // Reset statistics... and Close at the foot's right, as wide as their labels.
                let [(reset_x, reset_w), (close_x, close_w)] = winui::buttons_to_right(
                    &p,
                    550.0,
                    8.0,
                    &[
                        // i18n: Statistics window: a button: deletes the statistics record, after a question
                        (crate::i18n::mark("Reset statistics..."), 87.0),
                        ("Close", 87.0),
                    ],
                    220.0,
                )[..] else {
                    unreachable!("two buttons")
                };
                // After a reset: whether it worked, in the note's place.
                let note = match &reset {
                    // i18n: Statistics window: a note at its foot after Reset statistics...: the record was emptied
                    Some(Ok(())) => crate::i18n::t("The statistics were reset.").to_owned(),
                    Some(Err(e)) => crate::i18n::fmt(
                        // i18n: Statistics window: a note at its foot: Reset statistics... failed; {error} is the system's reason
                        crate::i18n::t("The statistics couldn't be reset: {error}"),
                        &[("error", e)],
                    ),
                    // i18n: Statistics window: a note at its foot: the statistics are kept and shown on this computer only
                    None => crate::i18n::t("Kept on this computer only.").to_owned(),
                };
                let ink = if matches!(reset, Some(Err(_))) {
                    winui::ERROR()
                } else {
                    winui::MUTED()
                };
                let (rc, cut) =
                    winui::text_fit(&p, o.x + 12.0, o.y + 406.0, &note, ink, o.x + reset_x - 8.0);
                if cut {
                    winui::full_on_hover(ui, rc, "stats-note", &note);
                }
                let can_reset = any && !asking;
                if winui::button(
                    ui,
                    r(o, reset_x, 393.0, reset_w, 21.0),
                    "Reset statistics...",
                    if can_reset {
                        ButtonKind::Normal
                    } else {
                        ButtonKind::Disabled
                    },
                    false,
                    None,
                )
                .clicked()
                    && can_reset
                {
                    self.ask_reset();
                }
                let close = winui::button(
                    ui,
                    r(o, close_x, 393.0, close_w, 21.0),
                    "Close",
                    ButtonKind::Normal,
                    false,
                    None,
                )
                .clicked();
                if close || (!asking && winui::escape_pressed(ui)) {
                    Outcome::Closed
                } else {
                    Outcome::Open
                }
            },
        )
    }
}

/// A label and its value on one line: the label at `x`, the value from `value_x`.
fn pair(ui: &Ui, o: Pos2, x: f32, value_x: f32, y: f32, label: &str, value: &str) {
    let p = ui.painter();
    winui::text(p, o.x + x, o.y + y, label, winui::TEXT());
    let rc = winui::text(
        p,
        o.x + value_x,
        o.y + y,
        &crate::i18n::ltr(value),
        winui::TEXT(),
    );
    winui::readable(ui, rc, ("stats-pair", label), &format!("{label} {value}"));
}

/// The column where values start after `labels` at `x` (at least `least`).
fn value_column(ui: &Ui, x: f32, labels: &[&str], least: f32) -> f32 {
    winui::label_column(ui.painter(), x, labels, least)
}

/// A section's heading.
fn heading(ui: &Ui, o: Pos2, x: f32, y: f32, text: &str) {
    winui::text(ui.painter(), o.x + x, o.y + y, text, winui::TEXT());
}

fn speed_text(bps: Option<f64>) -> String {
    // i18n: Statistics window: no speed to show (nothing timed in the period)
    bps.map_or_else(|| crate::i18n::t("None yet").to_owned(), model::rate)
}

/// Summary: data downloaded, files finished, time spent downloading, average speed, and the
/// data per day (per month for a year or all time) as bars.
fn summary_page(ui: &mut Ui, o: Pos2, s: &Summary, period: Period) {
    let labels = [
        // i18n: Statistics window, Summary: the data in the downloads finished in the period
        crate::i18n::t("Data downloaded:"),
        // i18n: Statistics window, Summary: how many downloads finished in the period
        crate::i18n::t("Files finished:"),
        // i18n: Statistics window, Summary: the time downloads were receiving data (paused, queued or waiting doesn't count)
        crate::i18n::t("Time spent downloading:"),
        // i18n: Statistics window, Summary: the data over the time spent downloading
        crate::i18n::t("Average speed:"),
    ];
    let vx = value_column(ui, 24.0, &labels, 180.0);
    let values = [
        model::size(s.bytes),
        crate::i18n::integer(s.files),
        model::time(s.active_ms as f64 / 1000.0),
        speed_text(s.speed),
    ];
    for (k, (l, v)) in labels.iter().zip(values.iter()).enumerate() {
        pair(ui, o, 24.0, vx, 86.0 + 20.0 * k as f32, l, v);
    }
    let chart_title = if period.by_month() {
        // i18n: Statistics window, Summary: the chart's title: data finished each month
        crate::i18n::t("Data per month")
    } else {
        // i18n: Statistics window, Summary: the chart's title: data finished each day
        crate::i18n::t("Data per day")
    };
    heading(ui, o, 24.0, 182.0, chart_title);
    let values: Vec<u64> = s.over_time.iter().map(|d| d.1).collect();
    let tips: Vec<String> = s
        .over_time
        .iter()
        .map(|(d, b)| {
            let when = if period.by_month() {
                d.format("%Y-%m").to_string()
            } else {
                crate::regional::short_date(*d)
            };
            format!(
                "{}: {}",
                crate::i18n::ltr(&when),
                crate::i18n::ltr(&model::size(*b))
            )
        })
        .collect();
    let rc = r(o, 24.0, 192.0, 512.0, 150.0);
    let most = values.iter().copied().max().unwrap_or(0);
    winui::bar_chart(ui, rc, &values, &tips, "stats-chart");
    let p = ui.painter();
    if most > 0 {
        let top = crate::i18n::fmt(
            // i18n: Statistics window, Summary: beside the chart: its tallest bar's data; {size} is e.g. 1.2 GB
            crate::i18n::t("Most: {size}"),
            &[("size", &crate::i18n::ltr(&model::size(most)))],
        );
        winui::text_right(p, o.x + 536.0, o.y + 182.0, &top, winui::MUTED());
    }
    if let (Some(first), Some(last)) = (tips.first(), tips.last()) {
        let first = first.split(':').next().unwrap_or_default();
        let last = last.split(':').next().unwrap_or_default();
        winui::text(p, o.x + 24.0, o.y + 358.0, first, winui::MUTED());
        winui::text_right(p, o.x + 536.0, o.y + 358.0, last, winui::MUTED());
    }
    if s.files == 0 && s.failed == 0 && s.cancelled == 0 {
        // i18n: Statistics window: nothing recorded in the period
        let text = crate::i18n::t(
            "Nothing recorded in this period yet. Downloads count here once they finish, fail or are removed before finishing.",
        );
        winui::paragraph(
            p,
            o.x + 40.0,
            o.y + 250.0,
            text,
            winui::MUTED(),
            o.x + 520.0,
            13.0,
        );
    }
}

/// Where from: data and files by category and by kind of download, and the top sites with
/// their average speed.
fn sources_page(ui: &mut Ui, o: Pos2, s: &Summary) {
    // i18n: Statistics window, Where from: the list of categories (Video, Music...) with their data and files
    heading(ui, o, 24.0, 82.0, crate::i18n::t("By category"));
    // i18n: Statistics window, Where from: the list of kinds of download (files, videos, torrents...) with their data and files
    heading(ui, o, 292.0, 82.0, crate::i18n::t("By kind"));
    let cats: Vec<(String, u64, u64)> = s
        .categories
        .iter()
        .take(ROWS)
        .map(|(key, b, n)| (category_label(key), *b, *n))
        .collect();
    rows(ui, o, 24.0, 262.0, 102.0, &cats, "stats-cat");
    let kinds: Vec<(String, u64, u64)> = s
        .kinds
        .iter()
        .map(|(k, b, n)| (k.label().to_owned(), *b, *n))
        .collect();
    rows(ui, o, 292.0, 536.0, 102.0, &kinds, "stats-kind");
    // i18n: Statistics window, Where from: the sites MDM downloaded the most data from (host names only)
    heading(ui, o, 24.0, 252.0, crate::i18n::t("Top sites"));
    // i18n: Statistics window, Where from: the column of a site's average speed
    let speed_head = crate::i18n::t("Average speed");
    let p = ui.painter().clone();
    winui::text_right(&p, o.x + 536.0, o.y + 252.0, speed_head, winui::MUTED());
    if s.sites.is_empty() {
        // i18n: Statistics window: an empty list
        winui::text(
            &p,
            o.x + 40.0,
            o.y + 272.0,
            crate::i18n::t("None yet"),
            winui::MUTED(),
        );
    }
    for (k, site) in s.sites.iter().enumerate() {
        let y = 272.0 + 18.0 * k as f32;
        let host = winui::ellipsize(&p, &winui::tahoma(), &site.host, 200.0);
        let rc = winui::text(
            &p,
            o.x + 40.0,
            o.y + y,
            &crate::i18n::ltr(&host),
            winui::TEXT(),
        );
        if host != site.host {
            winui::full_on_hover(ui, rc, ("stats-site", k), &site.host);
        }
        let size = model::size(site.bytes);
        let files = files_text(site.files);
        let speed = speed_text(site.speed);
        winui::text_right(
            &p,
            o.x + 340.0,
            o.y + y,
            &crate::i18n::ltr(&size),
            winui::TEXT(),
        );
        winui::text_right(&p, o.x + 420.0, o.y + y, &files, winui::TEXT());
        winui::text_right(
            &p,
            o.x + 536.0,
            o.y + y,
            &crate::i18n::ltr(&speed),
            winui::TEXT(),
        );
        winui::readable(
            ui,
            Rect::from_min_max(
                pos2(o.x + 40.0, o.y + y - 12.0),
                pos2(o.x + 536.0, o.y + y + 4.0),
            ),
            ("stats-site-row", k),
            &format!("{}: {size}, {files}, {speed}", site.host),
        );
    }
}

/// "3 files".
fn files_text(n: u64) -> String {
    // i18n: Statistics window: how many downloads finished, in a list's row
    crate::i18n::tn(n, "{n} file", "{n} files").replace("{n}", &crate::i18n::integer(n))
}

/// A list of (name, data, files) rows from `x` to `right`, from baseline `y`.
fn rows(ui: &mut Ui, o: Pos2, x: f32, right: f32, y: f32, list: &[(String, u64, u64)], id: &str) {
    let p = ui.painter().clone();
    if list.is_empty() {
        winui::text(
            &p,
            o.x + x + 16.0,
            o.y + y,
            crate::i18n::t("None yet"),
            winui::MUTED(),
        );
    }
    for (k, (name, bytes, files)) in list.iter().enumerate() {
        let yy = y + 18.0 * k as f32;
        let size = model::size(*bytes);
        let files = files_text(*files);
        let name_room = right - x - 16.0 - 150.0;
        let shown = winui::ellipsize(&p, &winui::tahoma(), name, name_room);
        let rc = winui::text(&p, o.x + x + 16.0, o.y + yy, &shown, winui::TEXT());
        if shown != *name {
            winui::full_on_hover(ui, rc, (id, k), name);
        }
        winui::text_right(
            &p,
            o.x + right - 70.0,
            o.y + yy,
            &crate::i18n::ltr(&size),
            winui::TEXT(),
        );
        winui::text_right(&p, o.x + right, o.y + yy, &files, winui::TEXT());
        winui::readable(
            ui,
            Rect::from_min_max(
                pos2(o.x + x, o.y + yy - 12.0),
                pos2(o.x + right, o.y + yy + 4.0),
            ),
            (id, k, "row"),
            &format!("{name}: {size}, {files}"),
        );
    }
}

/// Reliability: finished, failed and cancelled with their shares, the most common failure
/// reasons, and the records.
fn reliability_page(ui: &mut Ui, o: Pos2, s: &Summary) {
    let total = s.files + s.failed + s.cancelled;
    let share = |n: u64| {
        if total == 0 {
            String::new()
        } else {
            format!(" ({})", crate::i18n::percent(n as f64 / total as f64, 0))
        }
    };
    let labels = [
        // i18n: Statistics window, Reliability: downloads that finished in the period
        crate::i18n::t("Finished:"),
        // i18n: Statistics window, Reliability: downloads that failed in the period (each failure counts)
        crate::i18n::t("Failed:"),
        // i18n: Statistics window, Reliability: downloads removed from the list before they finished, in the period
        crate::i18n::t("Removed before finishing:"),
    ];
    let vx = value_column(ui, 24.0, &labels, 180.0);
    let values = [
        format!("{}{}", crate::i18n::integer(s.files), share(s.files)),
        format!("{}{}", crate::i18n::integer(s.failed), share(s.failed)),
        format!(
            "{}{}",
            crate::i18n::integer(s.cancelled),
            share(s.cancelled)
        ),
    ];
    for (k, (l, v)) in labels.iter().zip(values.iter()).enumerate() {
        pair(ui, o, 24.0, vx, 86.0 + 20.0 * k as f32, l, v);
    }
    // i18n: Statistics window, Reliability: the reasons downloads failed most often in the period
    heading(
        ui,
        o,
        24.0,
        160.0,
        crate::i18n::t("Most common failure reasons"),
    );
    let p = ui.painter().clone();
    if s.reasons.is_empty() {
        winui::text(
            &p,
            o.x + 40.0,
            o.y + 180.0,
            crate::i18n::t("None yet"),
            winui::MUTED(),
        );
    }
    for (k, (key, n)) in s.reasons.iter().enumerate() {
        let y = 180.0 + 18.0 * k as f32;
        winui::text(
            &p,
            o.x + 40.0,
            o.y + y,
            &crate::stats::reason_text(key),
            winui::TEXT(),
        );
        winui::text_right(
            &p,
            o.x + 536.0,
            o.y + y,
            &crate::i18n::integer(*n),
            winui::TEXT(),
        );
    }
    // i18n: Statistics window, Reliability: the period's records (largest file, fastest download, busiest day)
    heading(ui, o, 24.0, 258.0, crate::i18n::t("Records"));
    let labels = [
        // i18n: Statistics window, Reliability → Records: the largest file finished
        crate::i18n::t("Largest file:"),
        // i18n: Statistics window, Reliability → Records: the highest average speed of one download
        crate::i18n::t("Fastest download:"),
        // i18n: Statistics window, Reliability → Records: the day with the most data finished
        crate::i18n::t("Busiest day:"),
    ];
    let vx = value_column(ui, 40.0, &labels, 180.0);
    let none = crate::i18n::t("None yet").to_owned();
    let values = [
        s.largest.map_or_else(|| none.clone(), model::size),
        s.fastest.map_or_else(|| none.clone(), model::rate),
        s.busiest.map_or(none.clone(), |(d, b)| {
            format!("{}, {}", crate::regional::short_date(d), model::size(b))
        }),
    ];
    for (k, (l, v)) in labels.iter().zip(values.iter()).enumerate() {
        pair(ui, o, 40.0, vx, 278.0 + 20.0 * k as f32, l, v);
    }
}

/// A category's name in the window from the record's key: a built-in one's (translated, as
/// renamed), else the user's own, which is its key.
fn category_label(key: &str) -> String {
    model::Category::BUILT_IN
        .iter()
        .find(|c| c.key() == key)
        .map_or_else(|| key.to_owned(), |c| c.label().into_owned())
}
