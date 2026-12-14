use crate::{append_history, scan_all, Orphan};
use ratatui::{
    backend::CrosstermBackend,
    layout::{Alignment, Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, List, ListItem, ListState, Paragraph, Wrap},
    Frame, Terminal,
};
use std::io;

const ACCENT: Color = Color::Rgb(255, 99, 71);
const UNIT: Color = Color::Rgb(255, 191, 0);
const DIM: Color = Color::Rgb(110, 110, 110);
const OK: Color = Color::Rgb(80, 200, 120);

struct Shot {
    orphans: Vec<Orphan>,
    state: ListState,
    status: String,
    scanned_at: String,
    confirm: Option<Orphan>,
}

impl Shot {
    fn new(orphans: Vec<Orphan>) -> Self {
        let mut state = ListState::default();
        if !orphans.is_empty() {
            state.select(Some(0));
        }
        let links = orphans.iter().filter(|o| o.kind == "symlink").count();
        Self {
            orphans,
            state,
            status: format!("{} 条软链 · {} 条 unit", links, 0),
            scanned_at: crate::now_hms(),
            confirm: None,
        }
        .refresh_status()
    }

    fn refresh_status(mut self) -> Self {
        let links = self.orphans.iter().filter(|o| o.kind == "symlink").count();
        let units = self.orphans.iter().filter(|o| o.kind == "unit").count();
        self.status = format!("{} 条软链 · {} 条 unit", links, units);
        self
    }

    fn rescan(&mut self) {
        self.orphans = scan_all();
        self.scanned_at = crate::now_hms();
        if self.orphans.is_empty() {
            self.state.select(None);
        } else {
            self.state.select(Some(0));
        }
        let links = self.orphans.iter().filter(|o| o.kind == "symlink").count();
        let units = self.orphans.iter().filter(|o| o.kind == "unit").count();
        self.status = format!("{} 条软链 · {} 条 unit", links, units);
    }
}

pub fn run_tui(orphans: Vec<Orphan>) -> io::Result<()> {
    let mut stdout = io::stdout();
    crossterm::terminal::enable_raw_mode()?;
    crossterm::execute!(
        stdout,
        crossterm::terminal::EnterAlternateScreen,
        crossterm::cursor::Hide
    )?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;
    let mut shot = Shot::new(orphans);

    let res = run_loop(&mut terminal, &mut shot);

    crossterm::execute!(
        terminal.backend_mut(),
        crossterm::cursor::Show,
        crossterm::terminal::LeaveAlternateScreen
    )?;
    crossterm::terminal::disable_raw_mode()?;
    res
}

fn run_loop(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    shot: &mut Shot,
) -> io::Result<()> {
    loop {
        terminal.draw(|f| draw(f, shot))?;
        let crossterm::event::Event::Key(key) = crossterm::event::read()? else { continue };
        if key.kind != crossterm::event::KeyEventKind::Press {
            continue;
        }

        // 确认对话框优先处理，避免误删
        if let Some(item) = shot.confirm.clone() {
            match key.code {
                crossterm::event::KeyCode::Char('y') => {
                    shot.confirm = None;
                    delete_selected(shot, &item);
                }
                _ => {
                    shot.confirm = None;
                    shot.status = "已取消删除".into();
                }
            }
            continue;
        }

        let n = shot.orphans.len();
        match key.code {
            crossterm::event::KeyCode::Char('q') | crossterm::event::KeyCode::Esc => return Ok(()),
            crossterm::event::KeyCode::Down | crossterm::event::KeyCode::Char('j') => {
                if n > 0 {
                    let i = shot.state.selected().unwrap_or(0).saturating_add(1).min(n - 1);
                    shot.state.select(Some(i));
                }
            }
            crossterm::event::KeyCode::Up | crossterm::event::KeyCode::Char('k') => {
                let i = shot.state.selected().unwrap_or(0).saturating_sub(1);
                shot.state.select(Some(i));
            }
            crossterm::event::KeyCode::Home | crossterm::event::KeyCode::Char('g') => {
                if n > 0 {
                    shot.state.select(Some(0));
                }
            }
            crossterm::event::KeyCode::End | crossterm::event::KeyCode::Char('G') => {
                if n > 0 {
                    shot.state.select(Some(n - 1));
                }
            }
            crossterm::event::KeyCode::Char('r') => shot.rescan(),
            crossterm::event::KeyCode::Char('d') | crossterm::event::KeyCode::Delete => {
                if let Some(i) = shot.state.selected() {
                    if let Some(item) = shot.orphans.get(i) {
                        shot.confirm = Some(item.clone());
                    }
                }
            }
            _ => {}
        }
    }
}

fn delete_selected(shot: &mut Shot, item: &Orphan) {
    if item.kind != "symlink" {
        shot.status = "unit 只能报告，不能删除".into();
        return;
    }
    match std::fs::remove_file(&item.path) {
        Ok(_) => {
            append_history(std::slice::from_ref(item));
            shot.orphans.retain(|o| o.path != item.path);
            let m = shot.orphans.len();
            if m == 0 {
                shot.state.select(None);
            } else {
                shot.state.select(Some(m.saturating_sub(1)));
            }
            let links = shot.orphans.iter().filter(|o| o.kind == "symlink").count();
            let units = shot.orphans.iter().filter(|o| o.kind == "unit").count();
            shot.status = format!("已删除 {} · 剩 {} 条软链 · {} 条 unit", item.path, links, units);
        }
        Err(e) => shot.status = format!("删除失败: {e}"),
    }
}

fn panel(title: &'static str) -> Block<'static> {
    Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(Color::Rgb(60, 60, 60)))
        .title(Span::styled(
            format!(" {title} "),
            Style::default().fg(DIM).add_modifier(Modifier::BOLD),
        ))
}

fn draw(f: &mut Frame, shot: &mut Shot) {
    let area = f.area();
    let outer = Layout::vertical([
        Constraint::Length(3),
        Constraint::Min(5),
        Constraint::Length(1),
    ])
    .split(area);

    draw_header(f, shot, outer[0]);

    let body = Layout::horizontal([Constraint::Percentage(72), Constraint::Percentage(28)])
        .split(outer[1]);
    draw_list(f, shot, body[0]);
    draw_details(f, shot, body[1]);

    draw_footer(f, shot.status.as_str(), outer[2]);

    if let Some(item) = &shot.confirm {
        draw_confirm(f, item, area);
    }
}

fn draw_confirm(f: &mut Frame, item: &Orphan, area: Rect) {
    if item.kind != "symlink" {
        return;
    }
    let width = area.width.min(72);
    let height = 9.min(area.height);
    let dialog = Rect {
        x: area.x + (area.width.saturating_sub(width)) / 2,
        y: area.y + (area.height.saturating_sub(height)) / 2,
        width,
        height,
    };
    f.render_widget(ratatui::widgets::Clear, dialog);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(ACCENT))
        .title(Span::styled(
            " 确认删除 ",
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        ))
        .style(Style::default().bg(Color::Rgb(24, 24, 24)));
    let lines = vec![
        Line::from(Span::styled("将永久删除该软链：", Style::default().fg(Color::White))),
        Line::from(Span::styled(item.path.clone(), Style::default().fg(ACCENT))),
        Line::from(Span::styled(
            format!("目标已失效  {}", item.target),
            Style::default().fg(DIM),
        )),
        Line::from(""),
        Line::from(vec![
            Span::styled(" y ", Style::default().fg(Color::Black).bg(OK)),
            Span::styled(" 确认   ", Style::default().fg(DIM)),
            Span::styled(" 任意其他键 ", Style::default().fg(Color::Black).bg(Color::Rgb(80, 80, 80))),
            Span::styled(" 取消", Style::default().fg(DIM)),
        ]),
    ];
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }).block(block), dialog);
}

fn draw_header(f: &mut Frame, shot: &Shot, area: Rect) {
    let title = Line::from(vec![
        Span::styled("◆ ", Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)),
        Span::styled(
            "orphan",
            Style::default().fg(Color::White).add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            "-cleanup",
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        ),
        Span::styled("   Linux 残留清理", Style::default().fg(DIM)),
    ]);
    let right = Span::styled(
        format!("{} ", shot.scanned_at),
        Style::default().fg(DIM),
    );
    let p = Paragraph::new(title).block(
        Block::default()
            .borders(Borders::BOTTOM)
            .border_style(Style::default().fg(Color::Rgb(60, 60, 60))),
    );
    f.render_widget(p, area);
    let r = Rect { x: area.width.saturating_sub(10), ..area };
    f.render_widget(Paragraph::new(right).alignment(Alignment::Right), r);
}

fn draw_list(f: &mut Frame, shot: &mut Shot, area: Rect) {
    let items: Vec<ListItem> = if shot.orphans.is_empty() {
        vec![ListItem::new(Line::from(vec![
            Span::styled("  ✓ ", Style::default().fg(OK).add_modifier(Modifier::BOLD)),
            Span::styled("没有发现孤儿条目，环境很干净", Style::default().fg(Color::Gray)),
        ]))]
    } else {
        shot.orphans
            .iter()
            .map(|o| {
                let (badge, color) = if o.kind == "unit" {
                    (" unit ", UNIT)
                } else {
                    (" link ", ACCENT)
                };
                ListItem::new(Line::from(vec![
                    Span::styled(badge, Style::default().fg(Color::Black).bg(color)),
                    Span::raw(" "),
                    Span::styled(o.path.clone(), Style::default().fg(Color::White)),
                    Span::styled("  →  ", Style::default().fg(DIM)),
                    Span::styled(o.target.clone(), Style::default().fg(Color::Rgb(150, 150, 150))),
                ]))
            })
            .collect()
    };
    let list = List::new(items)
        .block(panel("孤儿列表"))
        .highlight_style(
            Style::default()
                .bg(Color::Rgb(40, 40, 40))
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("▌ ");
    f.render_stateful_widget(list, area, &mut shot.state);
}

fn draw_details(f: &mut Frame, shot: &Shot, area: Rect) {
    let chunks = Layout::vertical([Constraint::Length(5), Constraint::Min(3)]).split(area);

    let stats = Paragraph::new(vec![
        Line::from(vec![
            Span::styled("● ", Style::default().fg(ACCENT)),
            Span::styled("软链 ", Style::default().fg(DIM)),
            Span::styled(
                shot.orphans.iter().filter(|o| o.kind == "symlink").count().to_string(),
                Style::default().fg(Color::White).add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(vec![
            Span::styled("● ", Style::default().fg(UNIT)),
            Span::styled("unit ", Style::default().fg(DIM)),
            Span::styled(
                shot.orphans.iter().filter(|o| o.kind == "unit").count().to_string(),
                Style::default().fg(Color::White).add_modifier(Modifier::BOLD),
            ),
        ]),
    ])
    .block(panel("统计"));
    f.render_widget(stats, chunks[0]);

    let (title, body) = match shot.state.selected().and_then(|i| shot.orphans.get(i)) {
        Some(o) => {
            let mut lines = vec![
                Line::from(Span::styled(
                    format!("类型    {}", if o.kind == "unit" { "systemd unit" } else { "软链" }),
                    Style::default().fg(DIM),
                )),
                Line::from(Span::styled("目标", Style::default().fg(DIM))),
                Line::from(Span::styled(
                    o.target.clone(),
                    Style::default().fg(Color::Rgb(150, 150, 150)),
                )),
                Line::from(""),
                Line::from(Span::styled("位置", Style::default().fg(DIM))),
                Line::from(Span::styled(o.path.clone(), Style::default().fg(Color::White))),
                Line::from(""),
            ];
            if o.kind == "unit" {
                lines.push(Line::from(Span::styled("处理", Style::default().fg(DIM))));
                lines.push(Line::from(Span::styled(
                    "systemctl --user disable --now <unit>",
                    Style::default().fg(UNIT),
                )));
            } else {
                lines.push(Line::from(Span::styled("处理", Style::default().fg(DIM))));
                lines.push(Line::from(Span::styled(
                    "按 d 删除该软链",
                    Style::default().fg(ACCENT),
                )));
            }
            ("详情", lines)
        }
        None => ("详情", vec![Line::from(Span::styled("未选中任何条目", Style::default().fg(DIM)))]),
    };
    f.render_widget(
        Paragraph::new(body).wrap(Wrap { trim: false }).block(panel(title)),
        chunks[1],
    );
}

fn draw_footer(f: &mut Frame, status: &str, area: Rect) {
    let keys = [
        ("↑↓ jk", "移动"),
        ("r", "重扫"),
        ("d", "删除"),
        ("q", "退出"),
    ];
    let mut spans = vec![Span::raw(" ")];
    for (k, label) in keys {
        spans.push(Span::styled(
            format!(" {k} "),
            Style::default().fg(Color::White).bg(Color::Rgb(55, 55, 55)),
        ));
        spans.push(Span::styled(format!(" {label}  "), Style::default().fg(DIM)));
    }
    f.render_widget(Paragraph::new(Line::from(spans)), area);
    if !status.is_empty() && area.width > 60 {
        let w = (status.len() as u16 + 2).min(area.width);
        let r = Rect { x: area.x + area.width - w, ..area };
        f.render_widget(Paragraph::new(Span::styled(status.to_string(), Style::default().fg(DIM))).alignment(Alignment::Right), r);
    }
}
