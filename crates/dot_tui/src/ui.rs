//! Rendering of the frame: header, footer and popups; each tab draws its own
//! body (`tabs::*`). Pure function of `App` (testable with `TestBackend`).

use ratatui::Frame;
use ratatui::layout::{Constraint, Flex, Layout, Rect};
use ratatui::style::{Style, Stylize};
use ratatui::text::Line;
use ratatui::widgets::{Block, Clear, Paragraph, Tabs, Wrap};

use crate::app::{App, Hover, Pending, Tab};

pub(crate) fn draw(f: &mut Frame, app: &mut App) {
    let [header, body, footer] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(0),
        Constraint::Length(1),
    ])
    .areas(f.area());

    draw_header(f, app, header);
    match app.tab {
        Tab::Links => app.links.draw(f, body, &app.repo.root),
        Tab::Profiles => app.profiles.draw(f, body, app.repo.active.as_deref()),
        Tab::Commands => app.commands.draw(f, body),
    }
    draw_footer(f, app, footer);
    if let Some(pending) = &app.confirm {
        draw_confirm(f, app, pending);
    }
    if let Some(hover) = &app.hover {
        draw_hover(f, hover);
    }
}

fn draw_header(f: &mut Frame, app: &App, area: Rect) {
    let [tabs, info] = Layout::horizontal([Constraint::Min(0), Constraint::Length(40)]).areas(area);
    f.render_widget(
        Tabs::new(["1 Links", "2 Profiles", "3 Commands"])
            .select(app.tab.index())
            .highlight_style(Style::new().green().bold()),
        tabs,
    );
    let profile = app.repo.active.as_deref().unwrap_or("(core only)");
    f.render_widget(
        Paragraph::new(Line::from(vec![
            "profile: ".dark_gray(),
            profile.cyan().bold(),
        ]))
        .right_aligned(),
        info,
    );
}

fn draw_footer(f: &mut Frame, app: &App, area: Rect) {
    let line = if !app.message.is_empty() {
        Line::from(app.message.clone().yellow())
    } else {
        let keys = match app.tab {
            Tab::Links => {
                "j/k gg/G move · K full row · d deploy · f --force · u rollback · r reload"
            }
            Tab::Profiles => {
                "h/l pane · j/k gg/G move · K full row · t file · Enter use · r reload"
            }
            Tab::Commands => {
                "j/k move · l/h packages · Space mark · i install marked · Enter run · n dry run · K details"
            }
        };
        Line::from(vec![
            keys.dark_gray(),
            "  ·  Tab/1-3 tabs · q quit".dark_gray(),
        ])
    };
    f.render_widget(Paragraph::new(line), area);
}

fn draw_hover(f: &mut Frame, hover: &Hover) {
    let width = (f.area().width.saturating_mul(4) / 5).max(20);
    // Wrapped line count, roughly: long paths take several rows.
    let inner = width.saturating_sub(2).max(1) as usize;
    let rows: usize = hover
        .lines
        .iter()
        .map(|l| l.chars().count().div_ceil(inner).max(1))
        .sum();
    let height = u16::try_from(rows).unwrap_or(u16::MAX).saturating_add(4);
    let area = centered(f.area(), width, height.min(f.area().height));
    let text: Vec<Line> = hover
        .lines
        .iter()
        .map(|l| Line::from(l.clone()))
        .chain([Line::from(""), Line::from("any key: close".dark_gray())])
        .collect();
    f.render_widget(Clear, area);
    f.render_widget(
        Paragraph::new(text).wrap(Wrap { trim: false }).block(
            Block::bordered()
                .title(format!(" {} ", hover.title))
                .border_style(Style::new().cyan()),
        ),
        area,
    );
}

fn draw_confirm(f: &mut Frame, app: &App, pending: &Pending) {
    let text = match pending {
        Pending::Deploy { force: false } => format!(
            "Deploy {} change(s)? Conflicts are skipped.\nUndo later with rollback (u).",
            app.links.pending_changes()
        ),
        Pending::Deploy { force: true } => format!(
            "Deploy {} change(s) with --force?\nConflicting real files are moved to the backup dir.",
            app.links.pending_changes()
        ),
        Pending::Rollback => "Roll back the most recent deploy?".into(),
        Pending::UseProfile(name) => format!(
            "Use profile `{}` on this machine?",
            name.as_deref().unwrap_or("(core only)")
        ),
        Pending::Run(args) | Pending::InstallMarked(args) => format!(
            "Run `dot {}`?\nThe TUI is suspended while it runs.",
            args.join(" ")
        ),
    };
    let area = centered(f.area(), 60, 6);
    f.render_widget(Clear, area);
    f.render_widget(
        Paragraph::new(format!("{text}\n\n[y] yes   [n] no"))
            .wrap(Wrap { trim: false })
            .block(
                Block::bordered()
                    .title(" Confirm ")
                    .border_style(Style::new().yellow()),
            ),
        area,
    );
}

fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let [v] = Layout::vertical([Constraint::Length(height)])
        .flex(Flex::Center)
        .areas(area);
    let [h] = Layout::horizontal([Constraint::Length(width)])
        .flex(Flex::Center)
        .areas(v);
    h
}
