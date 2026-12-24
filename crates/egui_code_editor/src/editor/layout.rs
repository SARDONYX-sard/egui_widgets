//! The layout of each line: syntax colors + diagnostic underlines + search matches.
//!
//! A line is a [`LayoutJob`] whose sections carry the colors from [`Language::highlight`],
//! an underline for every [`Diagnostic`] and a background for every search match. egui makes the
//! galley of it, and keeps that one while it is drawn in every frame.
//!
//! # Only the lines drawn
//! [`Lines`] makes the job of a line when it is asked for (those in view, and those of the minimap),
//! and keeps it until something it is made of changes: a frame costs as much for a text of 100 lines as
//! for one of 200,000. An edit changes the lines it is in; the others are still what they were.

use std::{
    collections::{HashMap, hash_map::Entry},
    ops::Range,
    sync::Arc,
};

use egui::{Color32, Stroke, text::LayoutJob};

use super::{minimap::Bar, placed::Font};
use crate::{
    document::Buffer,
    language::{Diagnostic, Language},
    search::Matcher,
};

/// The most lines kept: some times what a view and a minimap show.
const MAX_LINES: usize = 4000;

/// The lines laid out, kept between frames. Part of [`crate::CodeEditorState`].
#[derive(Debug, Default)]
pub(crate) struct LineCache {
    /// Of all that the lines are made of but their own text: see [`LineSource::key`].
    key: u64,
    lines: HashMap<usize, Line>,
}

#[derive(Debug)]
struct Line {
    job: LayoutJob,
    /// See [`Lines::bars`].
    bars: Option<Vec<Bar>>,
}

/// What the lines are made of.
#[derive(Clone, Copy)]
pub(crate) struct LineSource<'a> {
    pub(crate) buf: Buffer<'a>,
    pub(crate) language: &'a dyn Language,
    pub(crate) diagnostics: &'a [Diagnostic],
    pub(crate) search: Option<&'a Matcher>,
}

impl LineSource<'_> {
    /// Changes with anything the lines look different for.
    fn key(&self, ui: &egui::Ui, font: &Font) -> u64 {
        use std::hash::{Hash, Hasher};

        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        let text = (!self.language.colors_each_line_alone()).then(|| self.buf.revision());
        (text, self.search).hash(&mut hasher);
        for Diagnostic { line, columns, severity, .. } in self.diagnostics {
            (line, columns, severity).hash(&mut hasher);
        }
        font.id.hash(&mut hasher);
        (ui.visuals().dark_mode, ui.visuals().text_color()).hash(&mut hasher);
        hasher.finish()
    }
}

/// The lines of this frame, made as they are asked for.
pub(crate) struct Lines<'a> {
    source: LineSource<'a>,
    font: egui::FontId,
    /// The problems by their line, to find a line's without going through all.
    problems: Vec<&'a Diagnostic>,
    cache: &'a mut LineCache,
}

impl<'a> Lines<'a> {
    pub(crate) fn new(ui: &egui::Ui, font: &Font, source: LineSource<'a>, cache: &'a mut LineCache) -> Self {
        let key = source.key(ui, font);
        if cache.key != key || cache.lines.len() > MAX_LINES {
            *cache = LineCache { key, lines: HashMap::new() };
        }
        let mut problems: Vec<&Diagnostic> = source.diagnostics.iter().collect();
        problems.sort_by_key(|problem| problem.line);
        Self { source, font: font.id.clone(), problems, cache }
    }

    /// Line `line` laid out.
    pub(crate) fn galley(&mut self, ui: &egui::Ui, line: usize) -> Arc<egui::Galley> {
        let job = self.line(ui, line).job.clone();
        ui.fonts_mut(|fonts| fonts.layout_job(job))
    }

    /// The runs of one color of line `line`, for the minimap.
    pub(crate) fn bars(&mut self, ui: &egui::Ui, line: usize) -> &[Bar] {
        let Line { job, bars } = self.line(ui, line);
        bars.get_or_insert_with(|| super::minimap::bars_of(job))
    }

    fn line(&mut self, ui: &egui::Ui, line: usize) -> &mut Line {
        let Self { source, font, problems, cache } = self;
        let made = || Line { job: editor_line(ui.visuals(), *source, (font, problems), line), bars: None };
        match cache.lines.entry(line) {
            Entry::Occupied(kept) => {
                let kept = kept.into_mut();
                if kept.job.text != source.buf.line(line) {
                    *kept = made();
                }
                kept
            }
            Entry::Vacant(free) => free.insert(made()),
        }
    }
}

/// Line `line_no` of the editor: its colors, its problems underlined, its search matches marked.
fn editor_line(
    visuals: &egui::Visuals,
    source: LineSource<'_>,
    (font, problems): (&egui::FontId, &[&Diagnostic]),
    line_no: usize,
) -> LayoutJob {
    let line = source.buf.line(line_no);
    // Per-char style; lines are short so this is simpler than merging ranges.
    // e.g., `0.5 animmotion` -> [orange x3, default, blue x10]
    let mut styles = vec![(visuals.text_color(), None, Color32::TRANSPARENT); line.chars().count()];

    for (columns, color) in source.language.highlight_at(line_no, line, visuals) {
        fill(&mut styles, columns, |style| style.0 = color);
    }
    let first = problems.partition_point(|problem| problem.line < line_no);
    for problem in problems.iter().skip(first).take_while(|problem| problem.line == line_no) {
        // An empty range (e.g., a missing value at the line end) still gets one visible char.
        let start = problem.columns.start;
        let end = problem.columns.end.max(start.saturating_add(1));
        let color = problem.severity.color(visuals);
        fill(&mut styles, start..end, |style| style.1 = Some(color));
    }
    // e.g., Vim `/foo`: every `foo` gets a background.
    let match_bg = search_match_color(visuals);
    for columns in source.search.map(|matcher| matcher.find_all(line)).unwrap_or_default() {
        fill(&mut styles, columns, |style| style.2 = match_bg);
    }

    let mut job = LayoutJob { text: String::with_capacity(line.len()), ..LayoutJob::default() };
    job.wrap.max_width = f32::INFINITY;
    append_runs(&mut job, line, &styles, font);
    job
}

/// One highlighted line, for drawing code outside the editor.
///
/// e.g., a read-only preview that only lays out its visible rows:
/// `ui.label(code_editor::line_job(ui, line, &Xml))`
pub fn line_job(ui: &egui::Ui, line: &str, language: &dyn Language) -> LayoutJob {
    job_of(ui, line, language.highlight(line, ui.visuals()))
}

/// [`line_job`] of the `line_no`-th line (0-based), for a language whose lines mean what their
/// place says: see [`Language::highlight_at`].
pub fn line_job_at(ui: &egui::Ui, line_no: usize, line: &str, language: &dyn Language) -> LayoutJob {
    job_of(ui, line, language.highlight_at(line_no, line, ui.visuals()))
}

/// `line` in its `colored` ranges, the rest in the text color.
///
/// Drawing code asks for each visible line in every frame: only what the job keeps is allocated, and the colors.
fn job_of(ui: &egui::Ui, line: &str, colored: Vec<(Range<usize>, Color32)>) -> LayoutJob {
    let font_id = egui::TextStyle::Monospace.resolve(ui.style());

    let mut job = LayoutJob::default();
    job.wrap.max_width = f32::INFINITY;
    job.text.reserve(line.len());
    job.sections.reserve(colored.len().saturating_mul(2).saturating_add(1)); // Each range, and what is between them.

    let mut styles = vec![(ui.visuals().text_color(), None, Color32::TRANSPARENT); line.chars().count()];
    for (columns, color) in colored {
        fill(&mut styles, columns, |style| style.0 = color);
    }
    append_runs(&mut job, line, &styles, &font_id);
    job
}

/// The color, the underline and the background of a char.
type CharStyle = (Color32, Option<Color32>, Color32);

/// Changes the style of the chars at `columns`, those there are.
fn fill(styles: &mut [CharStyle], columns: Range<usize>, change: impl Fn(&mut CharStyle)) {
    let columns = columns.start..columns.end.min(styles.len());
    for style in styles.get_mut(columns).unwrap_or_default() {
        change(style);
    }
}

/// Emits one section per run of chars that share the same style. `styles`: of each char of `line`.
fn append_runs(job: &mut LayoutJob, line: &str, styles: &[CharStyle], font_id: &egui::FontId) {
    let mut rest = line;
    for run in styles.chunk_by(|a, b| a == b) {
        let Some(&(color, underline, background)) = run.first() else { continue };
        let end = rest.char_indices().nth(run.len()).map_or(rest.len(), |(at, _)| at);
        let (text, after) = rest.split_at(end);
        job.append(text, 0.0, egui::TextFormat { background, ..format(font_id, color, underline) });
        rest = after;
    }
}

/// Background of search matches (like Vim's `Search` highlight group).
fn search_match_color(visuals: &egui::Visuals) -> Color32 {
    if visuals.dark_mode {
        Color32::from_rgba_unmultiplied(230, 180, 60, 90)
    } else {
        Color32::from_rgba_unmultiplied(255, 210, 60, 150)
    }
}

fn format(font_id: &egui::FontId, color: Color32, underline: Option<Color32>) -> egui::TextFormat {
    egui::TextFormat {
        font_id: font_id.clone(),
        color,
        underline: underline.map_or(Stroke::NONE, |c| Stroke::new(1.5_f32, c)),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Severity, document::Document};

    struct Plain;
    impl Language for Plain {}

    /// A run per style: what is found, and a problem past the line's end, which has nothing to show on.
    #[test]
    fn a_line_has_its_matches_and_problems() {
        let document = Document::of("日 ab\nab");
        let buf = document.buffer("日 ab\nab");
        let problem = |line, columns| Diagnostic { line, columns, severity: Severity::Error, message: String::new() };
        let problems = [problem(1, 0..0), problem(0, 9..9)];
        let search = Matcher::with_options("b", false, false);
        let source = LineSource { buf, language: &Plain, diagnostics: &problems, search: search.as_ref() };
        let runs = |line| {
            let visuals = egui::Visuals::dark();
            let font = egui::FontId::monospace(12.0);
            let job = editor_line(&visuals, source, (&font, &[&problems[1], &problems[0]]), line);
            let styles = job.sections.iter().map(|section| {
                let found = section.format.background != Color32::TRANSPARENT;
                (section.byte_range.end.0, found, section.format.underline != Stroke::NONE)
            });
            styles.collect::<Vec<_>>()
        };
        assert_eq!(runs(0), [(5, false, false), (6, true, false)]);
        assert_eq!(runs(1), [(1, false, true), (2, true, false)], "the char at an empty problem");
    }
    /// Counts how often it colors a line.
    #[derive(Default)]
    struct Counted {
        colored: std::cell::Cell<usize>,
        reads_all: bool,
    }

    impl Language for Counted {
        fn highlight(&self, _line: &str, _visuals: &egui::Visuals) -> Vec<(Range<usize>, Color32)> {
            self.colored.set(self.colored.get().saturating_add(1));
            Vec::new()
        }

        fn colors_each_line_alone(&self) -> bool {
            !self.reads_all
        }
    }

    /// An edit colors the line it is in; all in view only for a language that has to read the text.
    #[test]
    fn an_edit_colors_its_line() {
        for (reads_all, colored) in [(false, [3, 3, 4]), (true, [3, 3, 6])] {
            let language = Counted { reads_all, ..Counted::default() };
            let (mut cache, mut document) = (LineCache::default(), Document::default());
            let counts = ["a\nb\nc", "a\nb\nc", "a\nbx\nc"].map(|text| {
                document.sync(text, crate::document::Seen::default());
                egui::__run_test_ui(|ui| {
                    let source =
                        LineSource { buf: document.buffer(text), language: &language, diagnostics: &[], search: None };
                    let mut lines = Lines::new(ui, &Font::of(ui), source, &mut cache);
                    let texts: Vec<_> = (0..3).map(|line| lines.line(ui, line).job.text.clone()).collect();
                    assert_eq!(texts.join("\n"), text);
                });
                language.colored.get()
            });
            assert_eq!(counts, colored);
        }
    }
}
