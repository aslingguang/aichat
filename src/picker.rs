use crate::i18n::tr;

use anyhow::Result;
use crossterm::{
    cursor,
    event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers},
    execute, queue,
    style::{self, Attribute, Color, ResetColor, SetAttribute, SetForegroundColor},
    terminal::{self, ClearType, EnterAlternateScreen, LeaveAlternateScreen},
};
use fuzzy_matcher::{skim::SkimMatcherV2, FuzzyMatcher};
use std::io::{stderr, IsTerminal, Stderr, Write};
use unicode_width::UnicodeWidthChar;

#[derive(Debug, Clone)]
pub struct PickerItem {
    pub value: String,
    pub label: String,
    pub search_secondary: String,
    pub detail: String,
    pub preview: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchMode {
    Both,
    NameOnly,
    ContentOnly,
}

impl SearchMode {
    pub fn next(self) -> Self {
        match self {
            SearchMode::Both => SearchMode::NameOnly,
            SearchMode::NameOnly => SearchMode::ContentOnly,
            SearchMode::ContentOnly => SearchMode::Both,
        }
    }

    pub fn display_label(self) -> &'static str {
        match self {
            SearchMode::Both => tr("Name+Content", "名称+内容"),
            SearchMode::NameOnly => tr("Name only", "仅名称"),
            SearchMode::ContentOnly => tr("Content only", "仅内容"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct PickerOptions {
    pub title: String,
    pub initial_query: String,
    pub enable_search_modes: bool,
    pub show_preview: bool,
}

pub fn parse_effective_query<'a>(
    query: &'a str,
    mode: SearchMode,
    enable_modes: bool,
) -> (SearchMode, &'a str) {
    if !enable_modes {
        return (mode, query);
    }
    if let Some(rest) = query.strip_prefix("n:") {
        return (SearchMode::NameOnly, rest.trim_start());
    }
    if let Some(rest) = query.strip_prefix("name:") {
        return (SearchMode::NameOnly, rest.trim_start());
    }
    if let Some(rest) = query.strip_prefix("c:") {
        return (SearchMode::ContentOnly, rest.trim_start());
    }
    if let Some(rest) = query.strip_prefix("content:") {
        return (SearchMode::ContentOnly, rest.trim_start());
    }
    (mode, query)
}

pub fn filter_items(
    items: &[PickerItem],
    query: &str,
    mode: SearchMode,
    enable_modes: bool,
) -> Vec<(usize, i64)> {
    let (effective_mode, effective_query) = parse_effective_query(query, mode, enable_modes);
    let trimmed = effective_query.trim();
    if trimmed.is_empty() {
        return (0..items.len()).map(|i| (i, 0)).collect();
    }

    let matcher = SkimMatcherV2::default();
    let mut scored: Vec<(usize, i64)> = items
        .iter()
        .enumerate()
        .filter_map(|(idx, item)| {
            let score = match effective_mode {
                SearchMode::NameOnly => matcher.fuzzy_match(&item.label, trimmed),
                SearchMode::ContentOnly => {
                    if item.search_secondary.is_empty() {
                        None
                    } else {
                        matcher.fuzzy_match(&item.search_secondary, trimmed)
                    }
                }
                SearchMode::Both => {
                    let s1 = matcher
                        .fuzzy_match(&item.label, trimmed)
                        .map(|s| s.saturating_mul(2).saturating_add(10));
                    let s2 = if item.search_secondary.is_empty() {
                        None
                    } else {
                        matcher.fuzzy_match(&item.search_secondary, trimmed)
                    };
                    match (s1, s2) {
                        (Some(a), Some(b)) => Some(a.max(b)),
                        (Some(a), None) => Some(a),
                        (None, Some(b)) => Some(b),
                        (None, None) => None,
                    }
                }
            }?;
            Some((idx, score))
        })
        .collect();

    scored.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    scored
}

pub fn truncate_to_width(text: &str, max_width: usize) -> String {
    if max_width == 0 {
        return String::new();
    }
    let mut out = String::new();
    let mut width = 0usize;
    for ch in text.chars() {
        let ch_clean = if ch == '\t' || ch == '\n' || ch == '\r' {
            ' '
        } else {
            ch
        };
        let w = ch_clean.width().unwrap_or(0);
        if width + w > max_width {
            break;
        }
        out.push(ch_clean);
        width += w;
    }
    out
}

fn select_preview_lines(preview: &str, effective_query: &str, max_lines: usize) -> Vec<String> {
    if max_lines == 0 || preview.is_empty() {
        return Vec::new();
    }
    let all_lines: Vec<&str> = preview.lines().collect();
    if all_lines.len() <= max_lines {
        return all_lines.into_iter().map(|s| s.to_string()).collect();
    }

    let q_lower = effective_query.trim().to_ascii_lowercase();
    let match_idx = if q_lower.is_empty() {
        0
    } else {
        all_lines
            .iter()
            .position(|l| l.to_ascii_lowercase().contains(&q_lower))
            .unwrap_or(0)
    };

    let half = max_lines / 2;
    let start = match_idx.saturating_sub(half);
    let end = (start + max_lines).min(all_lines.len());
    let start = end.saturating_sub(max_lines);
    all_lines[start..end]
        .iter()
        .map(|s| s.to_string())
        .collect()
}

#[cfg(windows)]
extern "system" {
    fn GetConsoleOutputCP() -> u32;
    fn SetConsoleOutputCP(code_page_id: u32) -> i32;
    fn GetConsoleCP() -> u32;
    fn SetConsoleCP(code_page_id: u32) -> i32;
}

struct TerminalGuard {
    active: bool,
    #[cfg(windows)]
    prev_out_cp: u32,
    #[cfg(windows)]
    prev_in_cp: u32,
}

impl TerminalGuard {
    fn enter() -> Result<Self> {
        #[cfg(windows)]
        let (prev_out_cp, prev_in_cp) = unsafe {
            let out_cp = GetConsoleOutputCP();
            let in_cp = GetConsoleCP();
            if out_cp != 65001 {
                SetConsoleOutputCP(65001);
            }
            if in_cp != 65001 {
                SetConsoleCP(65001);
            }
            (out_cp, in_cp)
        };
        terminal::enable_raw_mode()?;
        let mut err = stderr();
        execute!(err, EnterAlternateScreen, cursor::Hide)?;
        Ok(Self {
            active: true,
            #[cfg(windows)]
            prev_out_cp,
            #[cfg(windows)]
            prev_in_cp,
        })
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        if self.active {
            let mut err = stderr();
            let _ = execute!(err, cursor::Show, LeaveAlternateScreen);
            let _ = terminal::disable_raw_mode();
            #[cfg(windows)]
            unsafe {
                if self.prev_out_cp != 0 && self.prev_out_cp != 65001 {
                    SetConsoleOutputCP(self.prev_out_cp);
                }
                if self.prev_in_cp != 0 && self.prev_in_cp != 65001 {
                    SetConsoleCP(self.prev_in_cp);
                }
            }
        }
    }
}

pub fn run_picker(items: &[PickerItem], opts: PickerOptions) -> Result<Option<String>> {
    if items.is_empty() {
        return Ok(None);
    }
    if !stderr().is_terminal() {
        anyhow::bail!(
            "{}",
            tr(
                "Interactive picker requires a terminal (TTY).",
                "交互式选择器需要终端 (TTY) 环境。"
            )
        );
    }

    let _guard = TerminalGuard::enter()?;
    let mut err = stderr();
    let mut query = opts.initial_query.clone();
    let mut mode = SearchMode::Both;
    let mut selected = 0usize;
    let mut scroll_offset = 0usize;

    loop {
        let filtered = filter_items(items, &query, mode, opts.enable_search_modes);
        if filtered.is_empty() {
            selected = 0;
            scroll_offset = 0;
        } else if selected >= filtered.len() {
            selected = filtered.len() - 1;
        }

        let (cols, rows) = terminal::size().unwrap_or((80, 24));
        let width = cols.max(20) as usize;
        let height = rows.max(8) as usize;

        let preview_lines_budget = if opts.show_preview && height >= 14 {
            (height / 3).clamp(4, 8)
        } else {
            0
        };
        let preview_section_rows = if preview_lines_budget > 0 {
            preview_lines_budget + 1 // separator + preview lines
        } else {
            0
        };
        // Header (1) + Input (1) + Footer (1) = 3 fixed rows
        let list_height = height.saturating_sub(3 + preview_section_rows).max(1);

        if selected < scroll_offset {
            scroll_offset = selected;
        } else if selected >= scroll_offset + list_height {
            scroll_offset = selected + 1 - list_height;
        }

        render_picker_frame(
            &mut err,
            items,
            &filtered,
            &opts,
            &query,
            mode,
            selected,
            scroll_offset,
            list_height,
            preview_lines_budget,
            width,
        )?;

        match event::read()? {
            Event::Key(KeyEvent {
                code,
                modifiers,
                kind,
                ..
            }) => {
                if kind != KeyEventKind::Press {
                    continue;
                }
                if modifiers.contains(KeyModifiers::CONTROL) {
                    match code {
                        KeyCode::Char('c') | KeyCode::Char('g') | KeyCode::Char('q') => {
                            return Ok(None);
                        }
                        KeyCode::Char('t') if opts.enable_search_modes => {
                            mode = mode.next();
                            selected = 0;
                            scroll_offset = 0;
                            continue;
                        }
                        KeyCode::Char('u') => {
                            query.clear();
                            selected = 0;
                            scroll_offset = 0;
                            continue;
                        }
                        KeyCode::Char('p') => {
                            if selected > 0 {
                                selected -= 1;
                            }
                            continue;
                        }
                        KeyCode::Char('n') => {
                            if !filtered.is_empty() && selected + 1 < filtered.len() {
                                selected += 1;
                            }
                            continue;
                        }
                        _ => {}
                    }
                }

                match code {
                    KeyCode::Esc => return Ok(None),
                    KeyCode::Enter => {
                        if let Some(&(idx, _)) = filtered.get(selected) {
                            return Ok(Some(items[idx].value.clone()));
                        }
                        return Ok(None);
                    }
                    KeyCode::Up => {
                        if selected > 0 {
                            selected -= 1;
                        }
                    }
                    KeyCode::Down => {
                        if !filtered.is_empty() && selected + 1 < filtered.len() {
                            selected += 1;
                        }
                    }
                    KeyCode::PageUp => {
                        selected = selected.saturating_sub(list_height);
                    }
                    KeyCode::PageDown => {
                        if !filtered.is_empty() {
                            selected = (selected + list_height).min(filtered.len() - 1);
                        }
                    }
                    KeyCode::Home => {
                        selected = 0;
                    }
                    KeyCode::End => {
                        if !filtered.is_empty() {
                            selected = filtered.len() - 1;
                        }
                    }
                    KeyCode::Backspace => {
                        query.pop();
                        selected = 0;
                        scroll_offset = 0;
                    }
                    KeyCode::Char(ch)
                        if !modifiers.contains(KeyModifiers::CONTROL)
                            && !modifiers.contains(KeyModifiers::ALT) =>
                    {
                        query.push(ch);
                        selected = 0;
                        scroll_offset = 0;
                    }
                    _ => {}
                }
            }
            Event::Resize(_, _) => continue,
            _ => {}
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_picker_frame(
    err: &mut Stderr,
    items: &[PickerItem],
    filtered: &[(usize, i64)],
    opts: &PickerOptions,
    query: &str,
    mode: SearchMode,
    selected: usize,
    scroll_offset: usize,
    list_height: usize,
    preview_lines_budget: usize,
    width: usize,
) -> Result<()> {
    let mut buf: Vec<u8> = Vec::with_capacity(4096);
    queue!(
        buf,
        cursor::MoveTo(0, 0),
        terminal::Clear(ClearType::All)
    )?;

    let (effective_mode, effective_query) =
        parse_effective_query(query, mode, opts.enable_search_modes);

    // Header row
    let mode_badge = if opts.enable_search_modes {
        format!(" [{}]", effective_mode.display_label())
    } else {
        String::new()
    };
    let header_text = format!(
        "{}{}  ({}/{})",
        opts.title,
        mode_badge,
        filtered.len(),
        items.len()
    );
    queue!(
        buf,
        SetForegroundColor(Color::Cyan),
        SetAttribute(Attribute::Bold),
        style::Print(truncate_to_width(&header_text, width)),
        SetAttribute(Attribute::Reset),
        ResetColor,
        cursor::MoveToNextLine(1)
    )?;

    // Input row
    queue!(
        buf,
        SetForegroundColor(Color::Yellow),
        style::Print("> "),
        ResetColor,
        style::Print(truncate_to_width(&format!("{query}_"), width.saturating_sub(2))),
        cursor::MoveToNextLine(1)
    )?;

    // List rows
    for row_idx in 0..list_height {
        let item_pos = scroll_offset + row_idx;
        if let Some(&(item_idx, _)) = filtered.get(item_pos) {
            let item = &items[item_idx];
            let is_sel = item_pos == selected;
            let prefix = if is_sel { "❯ " } else { "  " };
            let text = if item.detail.is_empty() {
                format!("{prefix}{}", item.label)
            } else {
                format!("{prefix}{}  {}", item.label, item.detail)
            };
            let line = truncate_to_width(&text, width);
            if is_sel {
                queue!(
                    buf,
                    SetForegroundColor(Color::Black),
                    style::SetBackgroundColor(Color::Cyan),
                    style::Print(line),
                    ResetColor
                )?;
            } else {
                queue!(
                    buf,
                    SetForegroundColor(Color::Green),
                    style::Print(prefix),
                    ResetColor,
                    style::Print(truncate_to_width(
                        if item.detail.is_empty() {
                            item.label.clone()
                        } else {
                            format!("{}  {}", item.label, item.detail)
                        }
                        .as_str(),
                        width.saturating_sub(2)
                    ))
                )?;
            }
        } else if row_idx == 0 && filtered.is_empty() {
            queue!(
                buf,
                SetForegroundColor(Color::DarkGrey),
                style::Print(truncate_to_width(
                    tr("  (No matching items)", "  （无匹配结果）"),
                    width
                )),
                ResetColor
            )?;
        }
        queue!(buf, cursor::MoveToNextLine(1))?;
    }

    // Preview section
    if preview_lines_budget > 0 {
        let sep = "─".repeat(width.min(120));
        queue!(
            buf,
            SetForegroundColor(Color::DarkGrey),
            style::Print(truncate_to_width(&sep, width)),
            ResetColor,
            cursor::MoveToNextLine(1)
        )?;
        let preview_lines = filtered
            .get(selected)
            .map(|&(idx, _)| {
                select_preview_lines(&items[idx].preview, effective_query, preview_lines_budget)
            })
            .unwrap_or_default();
        for p_idx in 0..preview_lines_budget {
            if let Some(line) = preview_lines.get(p_idx) {
                queue!(
                    buf,
                    SetForegroundColor(Color::Grey),
                    style::Print(truncate_to_width(line, width)),
                    ResetColor
                )?;
            }
            queue!(buf, cursor::MoveToNextLine(1))?;
        }
    }

    // Footer row
    let hint = if opts.enable_search_modes {
        tr(
            "↑↓ Move | Enter Select | Ctrl+T Mode (or n:/c:) | Ctrl+U Clear | Esc Cancel",
            "↑↓ 移动 | Enter 确认 | Ctrl+T 切换搜索范围(或输入 n:/c:) | Ctrl+U 清空 | Esc 取消",
        )
    } else {
        tr(
            "↑↓ Move | Enter Select | Ctrl+U Clear | Esc Cancel",
            "↑↓ 移动 | Enter 确认 | Ctrl+U 清空 | Esc 取消",
        )
    };
    queue!(
        buf,
        SetForegroundColor(Color::DarkGrey),
        style::Print(truncate_to_width(hint, width)),
        ResetColor
    )?;

    err.write_all(&buf)?;
    err.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_items() -> Vec<PickerItem> {
        vec![
            PickerItem {
                value: "work-rust".into(),
                label: "work-rust".into(),
                search_secondary: "How do lifetimes work in Rust borrow checker?".into(),
                detail: "[3 turns]".into(),
                preview: String::new(),
            },
            PickerItem {
                value: "cooking".into(),
                label: "cooking".into(),
                search_secondary: "Recipe for braised pork belly with soy sauce".into(),
                detail: "[2 turns]".into(),
                preview: String::new(),
            },
        ]
    }

    #[test]
    fn test_filter_items_search_modes_and_prefixes() {
        let items = sample_items();

        // Both mode matches content
        let res_both = filter_items(&items, "borrow", SearchMode::Both, true);
        assert_eq!(res_both.len(), 1);
        assert_eq!(items[res_both[0].0].value, "work-rust");

        // NameOnly mode ignores content
        let res_name = filter_items(&items, "borrow", SearchMode::NameOnly, true);
        assert!(res_name.is_empty());

        // ContentOnly mode matches content and ignores name-only token
        let res_content = filter_items(&items, "cooking", SearchMode::ContentOnly, true);
        assert!(res_content.is_empty());
        let res_content2 = filter_items(&items, "braised", SearchMode::ContentOnly, true);
        assert_eq!(res_content2.len(), 1);
        assert_eq!(items[res_content2[0].0].value, "cooking");

        // n: and c: prefix overrides
        let res_prefix_n = filter_items(&items, "n:cook", SearchMode::ContentOnly, true);
        assert_eq!(res_prefix_n.len(), 1);
        assert_eq!(items[res_prefix_n[0].0].value, "cooking");

        let res_prefix_c = filter_items(&items, "c:pork", SearchMode::NameOnly, true);
        assert_eq!(res_prefix_c.len(), 1);
        assert_eq!(items[res_prefix_c[0].0].value, "cooking");
    }

    #[test]
    fn test_truncate_to_width_cjk() {
        assert_eq!(truncate_to_width("hello world", 5), "hello");
        assert_eq!(truncate_to_width("中文测试", 4), "中文");
        assert_eq!(truncate_to_width("中文测试", 5), "中文");
    }
}
