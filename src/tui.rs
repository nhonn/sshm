use crate::storage::HostStore;
use anyhow::Result;
use crossterm::{
    event::{self, Event, KeyCode, KeyEvent, KeyModifiers},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use fuzzy_matcher::skim::SkimMatcherV2;
use fuzzy_matcher::FuzzyMatcher;
use ratatui::{
    backend::CrosstermBackend,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span, Text},
    widgets::{Block, Borders, Clear, List, ListItem, ListState, Padding, Paragraph, Wrap},
    Terminal,
};
use std::{io, time::Duration};

pub fn run_tui() -> Result<()> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;
    terminal.hide_cursor()?;

    let store = HostStore::load_default()?;
    let mut app = App::new(store);

    let res = run_loop(&mut terminal, &mut app);

    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;

    res
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InputMode {
    Normal,
    Search,
}

struct App {
    store: HostStore,
    search: String,
    selected: usize,
    list_state: ListState,
    matcher: SkimMatcherV2,
    input_mode: InputMode,
    show_help: bool,
    status: Option<String>,
}

impl App {
    fn new(store: HostStore) -> Self {
        let mut list_state = ListState::default();
        list_state.select(Some(0));
        Self {
            store,
            search: String::new(),
            selected: 0,
            list_state,
            matcher: SkimMatcherV2::default(),
            input_mode: InputMode::Normal,
            show_help: false,
            status: None,
        }
    }

    fn visible_hosts(&self) -> Vec<crate::model::Host> {
        let hosts = self.store.list(None);
        if self.search.is_empty() {
            return hosts;
        }
        let mut scored: Vec<(i64, crate::model::Host)> = hosts
            .into_iter()
            .filter_map(|h| {
                let text = h.searchable_text();
                self.matcher
                    .fuzzy_match(&text, &self.search)
                    .map(|score| (score, h))
            })
            .collect();
        scored.sort_by(|a, b| b.0.cmp(&a.0));
        scored.into_iter().map(|(_, h)| h).collect()
    }
}

enum Action {
    None,
    Exit,
    Connect(crate::model::Host),
}

fn run_loop(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    app: &mut App,
) -> Result<()> {
    loop {
        let hosts = app.visible_hosts();
        if app.selected >= hosts.len() && !hosts.is_empty() {
            app.selected = hosts.len() - 1;
        }
        app.list_state.select(if hosts.is_empty() {
            None
        } else {
            Some(app.selected)
        });

        terminal.draw(|f| {
            let area = f.area();
            let chunks = Layout::default()
                .direction(Direction::Vertical)
                .constraints([
                    Constraint::Length(3),
                    Constraint::Min(1),
                    Constraint::Length(1),
                ])
                .split(area);

            let search_line = search_line(app);
            let search = Paragraph::new(search_line).block(
                Block::default()
                    .title(Span::styled("SSHM", Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)))
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(Color::DarkGray))
                    .padding(Padding::new(1, 1, 0, 0)),
            );
            f.render_widget(search, chunks[0]);

            let main = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([Constraint::Percentage(45), Constraint::Percentage(55)])
                .split(chunks[1]);

            let items: Vec<ListItem> = hosts.iter().map(host_list_item).collect();

            let list = List::new(items)
                .block(
                    Block::default()
                        .title(Span::styled(
                            "Hosts",
                            Style::default().fg(Color::LightCyan).add_modifier(Modifier::BOLD),
                        ))
                        .borders(Borders::ALL)
                        .border_style(Style::default().fg(Color::DarkGray))
                        .padding(Padding::new(1, 1, 0, 0)),
                )
                .highlight_style(
                    Style::default()
                        .fg(Color::Black)
                        .bg(Color::Cyan)
                        .add_modifier(Modifier::BOLD),
                )
                .highlight_symbol("▶ ");
            f.render_stateful_widget(list, main[0], &mut app.list_state);

            let detail = selected_detail_text(hosts.get(app.selected));
            let detail = Paragraph::new(detail)
                .wrap(Wrap { trim: false })
                .block(
                    Block::default()
                        .title(Span::styled(
                            "Details",
                            Style::default().fg(Color::LightCyan).add_modifier(Modifier::BOLD),
                        ))
                        .borders(Borders::ALL)
                        .border_style(Style::default().fg(Color::DarkGray))
                        .padding(Padding::new(1, 1, 0, 0)),
                );
            f.render_widget(detail, main[1]);

            let bottom = bottom_line(app);
            let bottom = Paragraph::new(bottom).style(Style::default().fg(Color::DarkGray));
            f.render_widget(bottom, chunks[2]);

            if app.show_help {
                let popup = centered_rect(70, 70, area);
                f.render_widget(Clear, popup);
                let help = Paragraph::new(help_text())
                    .wrap(Wrap { trim: false })
                    .block(Block::default().title("Help").borders(Borders::ALL));
                f.render_widget(help, popup);
            }
        })?;

        if event::poll(Duration::from_millis(100))? {
            if let Event::Key(key) = event::read()? {
                match handle_key(app, key, &hosts)? {
                    Action::None => {}
                    Action::Exit => return Ok(()),
                    Action::Connect(host) => {
                        disable_raw_mode()?;
                        execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
                        terminal.show_cursor()?;
                        let res = crate::ssh::connect(&host);
                        execute!(terminal.backend_mut(), EnterAlternateScreen)?;
                        enable_raw_mode()?;
                        terminal.hide_cursor()?;
                        terminal.clear()?;
                        match res {
                            Ok(()) => app.status = Some("ssh finished".to_string()),
                            Err(e) => app.status = Some(e.to_string()),
                        }
                    }
                }
            }
        }
    }
}

fn handle_key(app: &mut App, key: KeyEvent, hosts: &[crate::model::Host]) -> Result<Action> {
    match (key.code, key.modifiers) {
        (KeyCode::Esc, _) => {
            if app.show_help {
                app.show_help = false;
                return Ok(Action::None);
            }
            if app.input_mode == InputMode::Search {
                app.input_mode = InputMode::Normal;
                return Ok(Action::None);
            }
            return Ok(Action::Exit);
        }
        (KeyCode::Char('c'), KeyModifiers::CONTROL) => return Ok(Action::Exit),
        (KeyCode::Up, _) => {
            if app.selected > 0 {
                app.selected -= 1;
            }
        }
        (KeyCode::Down, _) => {
            if app.selected + 1 < hosts.len() {
                app.selected += 1;
            }
        }
        (KeyCode::Enter, _) => {
            if let Some(h) = hosts.get(app.selected).cloned() {
                return Ok(Action::Connect(h));
            }
        }
        (KeyCode::Char('/'), _) => {
            app.input_mode = InputMode::Search;
        }
        (KeyCode::Char('?'), _) => {
            app.show_help = !app.show_help;
        }
        (KeyCode::Backspace, _) => {
            if app.input_mode == InputMode::Search {
                app.search.pop();
                app.selected = 0;
            }
        }
        (KeyCode::Char(ch), _) => {
            if app.input_mode == InputMode::Search && !key.modifiers.contains(KeyModifiers::CONTROL) {
                app.search.push(ch);
                app.selected = 0;
            }
        }
        _ => {}
    }
    Ok(Action::None)
}

fn host_auth_badge(host: &crate::model::Host) -> &'static str {
    if host.identity_file.is_some() {
        "key"
    } else if host.password_ref.is_some() {
        "pw"
    } else {
        "agent"
    }
}

fn host_list_item(host: &crate::model::Host) -> ListItem<'_> {
    let badge = host_auth_badge(host);
    let badge_style = match badge {
        "key" => Style::default().fg(Color::LightGreen).add_modifier(Modifier::BOLD),
        "pw" => Style::default().fg(Color::LightYellow).add_modifier(Modifier::BOLD),
        _ => Style::default().fg(Color::LightBlue).add_modifier(Modifier::BOLD),
    };

    let port = host.port.unwrap_or(22);
    let tags = host
        .tags
        .as_ref()
        .filter(|t| !t.is_empty())
        .map(|t| format!("  {}", t.join(", ")))
        .unwrap_or_default();

    let line1 = Line::from(vec![
        Span::raw("  "),
        Span::styled(format!("[{}]", badge), badge_style),
        Span::raw(" "),
        Span::styled(host.name.clone(), Style::default().fg(Color::White).add_modifier(Modifier::BOLD)),
    ]);

    let line2 = Line::from(vec![
        Span::raw("  "),
        Span::styled(
            format!("{}@{}:{}", host.user, host.host, port),
            Style::default().fg(Color::Gray),
        ),
        Span::styled(tags, Style::default().fg(Color::DarkGray)),
    ]);

    ListItem::new(Text::from(vec![line1, line2]))
}

fn selected_detail_text(host: Option<&crate::model::Host>) -> Text<'static> {
    let Some(host) = host else {
        return Text::from(vec![
            Line::from(Span::styled(
                "No hosts",
                Style::default().fg(Color::LightCyan).add_modifier(Modifier::BOLD),
            )),
            Line::from(""),
            Line::from("Use `sshm add ...` to create your first entry."),
        ]);
    };

    let port = host.port.unwrap_or(22);
    let mut lines = Vec::new();
    lines.push(Line::from(Span::styled(
        host.name.clone(),
        Style::default().fg(Color::White).add_modifier(Modifier::BOLD),
    )));
    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::styled("Target: ", Style::default().fg(Color::DarkGray)),
        Span::raw(format!("{}@{}:{}", host.user, host.host, port)),
    ]));
    lines.push(Line::from(vec![
        Span::styled("Auth: ", Style::default().fg(Color::DarkGray)),
        Span::styled(
            host_auth_badge(host).to_string(),
            Style::default().fg(Color::LightCyan).add_modifier(Modifier::BOLD),
        ),
    ]));
    if let Some(identity) = &host.identity_file {
        lines.push(Line::from(vec![
            Span::styled("Identity: ", Style::default().fg(Color::DarkGray)),
            Span::raw(identity.clone()),
        ]));
    }
    if let Some(tags) = &host.tags {
        if !tags.is_empty() {
            lines.push(Line::from(vec![
                Span::styled("Tags: ", Style::default().fg(Color::DarkGray)),
                Span::raw(tags.join(", ")),
            ]));
        }
    }
    lines.push(Line::from(vec![
        Span::styled("Created: ", Style::default().fg(Color::DarkGray)),
        Span::raw(format!("{}", host.created_at)),
    ]));
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "Command",
        Style::default().fg(Color::LightCyan).add_modifier(Modifier::BOLD),
    )));
    lines.push(Line::from(Span::styled(
        ssh_command_preview(host),
        Style::default().fg(Color::Gray),
    )));
    Text::from(lines)
}

fn ssh_command_preview(host: &crate::model::Host) -> String {
    let mut parts = vec!["ssh".to_string()];
    if let Some(port) = host.port {
        parts.push("-p".to_string());
        parts.push(port.to_string());
    }
    if let Some(identity) = &host.identity_file {
        parts.push("-i".to_string());
        parts.push(identity.clone());
    }
    parts.push(format!("{}@{}", host.user, host.host));
    parts.join(" ")
}

fn bottom_line(app: &App) -> Line<'static> {
    if app.show_help {
        return Line::from(vec![
            Span::styled("Esc", Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
            Span::raw(" close help"),
        ]);
    }

    let base = match app.input_mode {
        InputMode::Normal => "↑/↓ navigate   Enter connect   / search   ? help   Esc exit",
        InputMode::Search => "Type to search   Backspace delete   Esc done   Enter connect",
    };

    let mut spans = vec![Span::raw(base.to_string())];
    if let Some(status) = &app.status {
        spans.push(Span::raw("   |   "));
        spans.push(Span::styled(
            status.clone(),
            Style::default().fg(Color::LightYellow),
        ));
    }
    Line::from(spans)
}

fn help_text() -> Text<'static> {
    Text::from(vec![
        Line::from("Navigation"),
        Line::from("  ↑/↓      Move selection"),
        Line::from("  Enter    Connect (spawns system ssh)"),
        Line::from(""),
        Line::from("Search"),
        Line::from("  /        Enter search mode"),
        Line::from("  Backspace Delete a character"),
        Line::from("  Esc      Leave search mode"),
        Line::from(""),
        Line::from("General"),
        Line::from("  ?        Toggle this help"),
        Line::from("  Ctrl-C   Exit"),
    ])
}

fn search_line(app: &App) -> Line<'static> {
    let mode = match app.input_mode {
        InputMode::Normal => "NORMAL",
        InputMode::Search => "SEARCH",
    };
    let mode_style = match app.input_mode {
        InputMode::Normal => Style::default().fg(Color::LightBlue).add_modifier(Modifier::BOLD),
        InputMode::Search => Style::default().fg(Color::LightGreen).add_modifier(Modifier::BOLD),
    };
    let query = match app.input_mode {
        InputMode::Normal => app.search.clone(),
        InputMode::Search => format!("/{}", app.search),
    };
    Line::from(vec![
        Span::styled(mode.to_string(), mode_style),
        Span::raw("  "),
        Span::styled("Query: ", Style::default().fg(Color::DarkGray)),
        Span::raw(query),
        Span::raw("    "),
        Span::styled("? help", Style::default().fg(Color::DarkGray)),
    ])
}

fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
    let popup_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(r);
    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(popup_layout[1])[1]
}
