use crate::storage::{CommandStore, HostStore};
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

    let host_store = HostStore::load_default()?;
    let command_store = CommandStore::load_default()?;
    let mut app = App::new(host_store, command_store);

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ActiveView {
    Hosts,
    Commands,
}

struct App {
    host_store: HostStore,
    command_store: CommandStore,
    active_view: ActiveView,
    search: String,
    selected: usize,
    list_state: ListState,
    matcher: SkimMatcherV2,
    input_mode: InputMode,
    show_help: bool,
    status: Option<String>,
    modal: Option<Modal>,
}

impl App {
    fn new(host_store: HostStore, command_store: CommandStore) -> Self {
        let mut list_state = ListState::default();
        list_state.select(Some(0));
        Self {
            host_store,
            command_store,
            active_view: ActiveView::Hosts,
            search: String::new(),
            selected: 0,
            list_state,
            matcher: SkimMatcherV2::default(),
            input_mode: InputMode::Normal,
            show_help: false,
            status: None,
            modal: None,
        }
    }

    fn visible_hosts(&self) -> Vec<crate::model::Host> {
        let hosts = self.host_store.list(None);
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

    fn visible_commands(&self) -> Vec<crate::model::CommandPreset> {
        let commands = self.command_store.list();
        if self.search.is_empty() {
            return commands;
        }
        let mut scored: Vec<(i64, crate::model::CommandPreset)> = commands
            .into_iter()
            .filter_map(|c| {
                let text = c.searchable_text();
                self.matcher
                    .fuzzy_match(&text, &self.search)
                    .map(|score| (score, c))
            })
            .collect();
        scored.sort_by(|a, b| b.0.cmp(&a.0));
        scored.into_iter().map(|(_, c)| c).collect()
    }
}

enum Action {
    None,
    Exit,
    Connect(crate::model::Host),
    RunCommand(crate::model::CommandPreset),
}

enum Modal {
    AddHost(HostForm),
    EditHost(HostForm),
    DeleteHost(DeleteConfirm),
    AddCommand(CommandForm),
    EditCommand(CommandForm),
    DeleteCommand(DeleteConfirm),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AddField {
    Name,
    Host,
    User,
    Port,
    IdentityFile,
    Tags,
}

struct HostForm {
    field: AddField,
    original_name: Option<String>,
    created_at: Option<chrono::DateTime<chrono::Utc>>,
    password_ref: Option<String>,
    name: String,
    host: String,
    user: String,
    port: String,
    identity_file: String,
    tags: String,
    error: Option<String>,
}

impl HostForm {
    fn new_add() -> Self {
        Self {
            field: AddField::Name,
            original_name: None,
            created_at: None,
            password_ref: None,
            name: String::new(),
            host: String::new(),
            user: String::new(),
            port: String::new(),
            identity_file: String::new(),
            tags: String::new(),
            error: None,
        }
    }

    fn new_edit(host: &crate::model::Host) -> Self {
        Self {
            field: AddField::Name,
            original_name: Some(host.name.clone()),
            created_at: Some(host.created_at),
            password_ref: host.password_ref.clone(),
            name: host.name.clone(),
            host: host.host.clone(),
            user: host.user.clone(),
            port: host.port.map(|p| p.to_string()).unwrap_or_default(),
            identity_file: host.identity_file.clone().unwrap_or_default(),
            tags: host.tags.as_ref().map(|t| t.join(", ")).unwrap_or_default(),
            error: None,
        }
    }

    fn next_field(&mut self) {
        self.field = match self.field {
            AddField::Name => AddField::Host,
            AddField::Host => AddField::User,
            AddField::User => AddField::Port,
            AddField::Port => AddField::IdentityFile,
            AddField::IdentityFile => AddField::Tags,
            AddField::Tags => AddField::Name,
        };
    }

    fn prev_field(&mut self) {
        self.field = match self.field {
            AddField::Name => AddField::Tags,
            AddField::Host => AddField::Name,
            AddField::User => AddField::Host,
            AddField::Port => AddField::User,
            AddField::IdentityFile => AddField::Port,
            AddField::Tags => AddField::IdentityFile,
        };
    }

    fn active_mut(&mut self) -> &mut String {
        match self.field {
            AddField::Name => &mut self.name,
            AddField::Host => &mut self.host,
            AddField::User => &mut self.user,
            AddField::Port => &mut self.port,
            AddField::IdentityFile => &mut self.identity_file,
            AddField::Tags => &mut self.tags,
        }
    }

    fn active_label(&self) -> &'static str {
        match self.field {
            AddField::Name => "Name",
            AddField::Host => "Host",
            AddField::User => "User",
            AddField::Port => "Port",
            AddField::IdentityFile => "Identity File",
            AddField::Tags => "Tags",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CommandField {
    Name,
    Cli,
}

struct CommandForm {
    field: CommandField,
    original_name: Option<String>,
    created_at: Option<chrono::DateTime<chrono::Utc>>,
    name: String,
    cli: String,
    error: Option<String>,
}

impl CommandForm {
    fn new_add() -> Self {
        Self {
            field: CommandField::Name,
            original_name: None,
            created_at: None,
            name: String::new(),
            cli: String::new(),
            error: None,
        }
    }

    fn new_edit(command: &crate::model::CommandPreset) -> Self {
        Self {
            field: CommandField::Name,
            original_name: Some(command.name.clone()),
            created_at: Some(command.created_at),
            name: command.name.clone(),
            cli: command.cli.clone(),
            error: None,
        }
    }

    fn next_field(&mut self) {
        self.field = match self.field {
            CommandField::Name => CommandField::Cli,
            CommandField::Cli => CommandField::Name,
        };
    }

    fn prev_field(&mut self) {
        self.field = match self.field {
            CommandField::Name => CommandField::Cli,
            CommandField::Cli => CommandField::Name,
        };
    }

    fn active_mut(&mut self) -> &mut String {
        match self.field {
            CommandField::Name => &mut self.name,
            CommandField::Cli => &mut self.cli,
        }
    }

    fn active_label(&self) -> &'static str {
        match self.field {
            CommandField::Name => "Name",
            CommandField::Cli => "CLI",
        }
    }
}

struct DeleteConfirm {
    name: String,
    error: Option<String>,
}

fn run_loop(terminal: &mut Terminal<CrosstermBackend<io::Stdout>>, app: &mut App) -> Result<()> {
    loop {
        let hosts = app.visible_hosts();
        let commands = app.visible_commands();
        let active_len = match app.active_view {
            ActiveView::Hosts => hosts.len(),
            ActiveView::Commands => commands.len(),
        };
        if app.selected >= active_len && active_len > 0 {
            app.selected = active_len - 1;
        }
        app.list_state.select(if active_len == 0 {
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
                    .title(Span::styled(
                        "SSHM",
                        Style::default()
                            .fg(Color::Cyan)
                            .add_modifier(Modifier::BOLD),
                    ))
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(Color::DarkGray))
                    .padding(Padding::new(1, 1, 0, 0)),
            );
            f.render_widget(search, chunks[0]);

            let main = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([Constraint::Percentage(45), Constraint::Percentage(55)])
                .split(chunks[1]);

            let (list_title, items): (&str, Vec<ListItem>) = match app.active_view {
                ActiveView::Hosts => ("Hosts", hosts.iter().map(host_list_item).collect()),
                ActiveView::Commands => {
                    ("Commands", commands.iter().map(command_list_item).collect())
                }
            };

            let list = List::new(items)
                .block(
                    Block::default()
                        .title(Span::styled(
                            list_title,
                            Style::default()
                                .fg(Color::LightCyan)
                                .add_modifier(Modifier::BOLD),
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

            let detail = match app.active_view {
                ActiveView::Hosts => selected_host_detail_text(hosts.get(app.selected)),
                ActiveView::Commands => selected_command_detail_text(commands.get(app.selected)),
            };
            let detail = Paragraph::new(detail).wrap(Wrap { trim: false }).block(
                Block::default()
                    .title(Span::styled(
                        "Details",
                        Style::default()
                            .fg(Color::LightCyan)
                            .add_modifier(Modifier::BOLD),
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

            if let Some(modal) = &app.modal {
                match modal {
                    Modal::AddHost(form) => render_host_form(f, area, form, "Add Host"),
                    Modal::EditHost(form) => render_host_form(f, area, form, "Edit Host"),
                    Modal::DeleteHost(confirm) => {
                        render_delete_confirm(f, area, confirm, "Delete Host", "Delete this host?")
                    }
                    Modal::AddCommand(form) => render_command_form(f, area, form, "Add Command"),
                    Modal::EditCommand(form) => render_command_form(f, area, form, "Edit Command"),
                    Modal::DeleteCommand(confirm) => render_delete_confirm(
                        f,
                        area,
                        confirm,
                        "Delete Command",
                        "Delete this command?",
                    ),
                }
            }
        })?;

        if event::poll(Duration::from_millis(100))? {
            if let Event::Key(key) = event::read()? {
                match handle_key(app, key, &hosts, &commands)? {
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
                    Action::RunCommand(command) => {
                        disable_raw_mode()?;
                        execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
                        terminal.show_cursor()?;
                        let res = crate::runner::run_cli(&command.cli).map(|_| ());
                        execute!(terminal.backend_mut(), EnterAlternateScreen)?;
                        enable_raw_mode()?;
                        terminal.hide_cursor()?;
                        terminal.clear()?;
                        match res {
                            Ok(()) => app.status = Some("command finished".to_string()),
                            Err(e) => app.status = Some(e.to_string()),
                        }
                    }
                }
            }
        }
    }
}

fn handle_key(
    app: &mut App,
    key: KeyEvent,
    hosts: &[crate::model::Host],
    commands: &[crate::model::CommandPreset],
) -> Result<Action> {
    if app.modal.is_some() {
        return handle_modal_key(app, key);
    }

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
            let active_len = match app.active_view {
                ActiveView::Hosts => hosts.len(),
                ActiveView::Commands => commands.len(),
            };
            if app.selected + 1 < active_len {
                app.selected += 1;
            }
        }
        (KeyCode::Enter, _) => match app.active_view {
            ActiveView::Hosts => {
                if let Some(h) = hosts.get(app.selected).cloned() {
                    return Ok(Action::Connect(h));
                }
            }
            ActiveView::Commands => {
                if let Some(c) = commands.get(app.selected).cloned() {
                    return Ok(Action::RunCommand(c));
                }
            }
        },
        (KeyCode::Tab, _) => {
            if app.input_mode == InputMode::Normal && !app.show_help {
                app.active_view = match app.active_view {
                    ActiveView::Hosts => ActiveView::Commands,
                    ActiveView::Commands => ActiveView::Hosts,
                };
                app.selected = 0;
                app.status = None;
            }
        }
        (KeyCode::Char('/'), _) => {
            app.input_mode = InputMode::Search;
        }
        (KeyCode::Char('a'), _) => {
            if app.input_mode == InputMode::Normal && !app.show_help {
                app.modal = Some(match app.active_view {
                    ActiveView::Hosts => Modal::AddHost(HostForm::new_add()),
                    ActiveView::Commands => Modal::AddCommand(CommandForm::new_add()),
                });
                app.status = None;
            }
        }
        (KeyCode::Char('e'), _) => {
            if app.input_mode == InputMode::Normal && !app.show_help {
                match app.active_view {
                    ActiveView::Hosts => {
                        if let Some(host) = hosts.get(app.selected) {
                            app.modal = Some(Modal::EditHost(HostForm::new_edit(host)));
                            app.status = None;
                        }
                    }
                    ActiveView::Commands => {
                        if let Some(command) = commands.get(app.selected) {
                            app.modal = Some(Modal::EditCommand(CommandForm::new_edit(command)));
                            app.status = None;
                        }
                    }
                }
            }
        }
        (KeyCode::Char('d'), _) => {
            if app.input_mode == InputMode::Normal && !app.show_help {
                match app.active_view {
                    ActiveView::Hosts => {
                        if let Some(host) = hosts.get(app.selected) {
                            app.modal = Some(Modal::DeleteHost(DeleteConfirm {
                                name: host.name.clone(),
                                error: None,
                            }));
                            app.status = None;
                        }
                    }
                    ActiveView::Commands => {
                        if let Some(command) = commands.get(app.selected) {
                            app.modal = Some(Modal::DeleteCommand(DeleteConfirm {
                                name: command.name.clone(),
                                error: None,
                            }));
                            app.status = None;
                        }
                    }
                }
            }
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
            if app.input_mode == InputMode::Search && !key.modifiers.contains(KeyModifiers::CONTROL)
            {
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
        "key" => Style::default()
            .fg(Color::LightGreen)
            .add_modifier(Modifier::BOLD),
        "pw" => Style::default()
            .fg(Color::LightYellow)
            .add_modifier(Modifier::BOLD),
        _ => Style::default()
            .fg(Color::LightBlue)
            .add_modifier(Modifier::BOLD),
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
        Span::styled(
            host.name.clone(),
            Style::default()
                .fg(Color::White)
                .add_modifier(Modifier::BOLD),
        ),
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

fn command_list_item(command: &crate::model::CommandPreset) -> ListItem<'_> {
    let line1 = Line::from(vec![
        Span::raw("  "),
        Span::styled(
            command.name.clone(),
            Style::default()
                .fg(Color::White)
                .add_modifier(Modifier::BOLD),
        ),
    ]);

    let line2 = Line::from(vec![
        Span::raw("  "),
        Span::styled(command.cli.clone(), Style::default().fg(Color::Gray)),
    ]);

    ListItem::new(Text::from(vec![line1, line2]))
}

fn selected_host_detail_text(host: Option<&crate::model::Host>) -> Text<'static> {
    let Some(host) = host else {
        return Text::from(vec![
            Line::from(Span::styled(
                "No hosts",
                Style::default()
                    .fg(Color::LightCyan)
                    .add_modifier(Modifier::BOLD),
            )),
            Line::from(""),
            Line::from("Use `sshm add ...` to create your first entry."),
        ]);
    };

    let port = host.port.unwrap_or(22);
    let mut lines = Vec::new();
    lines.push(Line::from(Span::styled(
        host.name.clone(),
        Style::default()
            .fg(Color::White)
            .add_modifier(Modifier::BOLD),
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
            Style::default()
                .fg(Color::LightCyan)
                .add_modifier(Modifier::BOLD),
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
        Style::default()
            .fg(Color::LightCyan)
            .add_modifier(Modifier::BOLD),
    )));
    lines.push(Line::from(Span::styled(
        ssh_command_preview(host),
        Style::default().fg(Color::Gray),
    )));
    Text::from(lines)
}

fn selected_command_detail_text(command: Option<&crate::model::CommandPreset>) -> Text<'static> {
    let Some(command) = command else {
        return Text::from(vec![
            Line::from(Span::styled(
                "No commands",
                Style::default()
                    .fg(Color::LightCyan)
                    .add_modifier(Modifier::BOLD),
            )),
            Line::from(""),
            Line::from("Use `sshm cmd add --name ... --cli ...` to create your first entry."),
        ]);
    };

    let mut lines = Vec::new();
    lines.push(Line::from(Span::styled(
        command.name.clone(),
        Style::default()
            .fg(Color::White)
            .add_modifier(Modifier::BOLD),
    )));
    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::styled("Created: ", Style::default().fg(Color::DarkGray)),
        Span::raw(format!("{}", command.created_at)),
    ]));
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "CLI",
        Style::default()
            .fg(Color::LightCyan)
            .add_modifier(Modifier::BOLD),
    )));
    lines.push(Line::from(Span::styled(
        command.cli.clone(),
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
            Span::styled(
                "Esc",
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw(" close help"),
        ]);
    }

    let enter_action = match app.active_view {
        ActiveView::Hosts => "connect",
        ActiveView::Commands => "run",
    };
    let base = match app.input_mode {
        InputMode::Normal => format!(
            "↑/↓ navigate   Enter {}   Tab switch   a add   e edit   d delete   / search   ? help   Esc exit",
            enter_action
        ),
        InputMode::Search => format!(
            "Type to search   Backspace delete   Esc done   Enter {}",
            enter_action
        ),
    };

    let mut spans = vec![Span::raw(base)];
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
        Line::from("  Enter    Connect (Hosts view) / Run (Commands view)"),
        Line::from("  Tab      Switch Hosts/Commands"),
        Line::from("  a        Add entry"),
        Line::from("  e        Edit selected entry"),
        Line::from("  d        Delete selected entry"),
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
        InputMode::Normal => Style::default()
            .fg(Color::LightBlue)
            .add_modifier(Modifier::BOLD),
        InputMode::Search => Style::default()
            .fg(Color::LightGreen)
            .add_modifier(Modifier::BOLD),
    };
    let query = match app.input_mode {
        InputMode::Normal => app.search.clone(),
        InputMode::Search => format!("/{}", app.search),
    };
    let view = match app.active_view {
        ActiveView::Hosts => "Hosts",
        ActiveView::Commands => "Commands",
    };
    Line::from(vec![
        Span::styled(mode.to_string(), mode_style),
        Span::raw("  "),
        Span::styled("View: ", Style::default().fg(Color::DarkGray)),
        Span::raw(view),
        Span::raw("  "),
        Span::styled("Query: ", Style::default().fg(Color::DarkGray)),
        Span::raw(query),
        Span::raw("    "),
        Span::styled("a add", Style::default().fg(Color::DarkGray)),
        Span::raw("  "),
        Span::styled("e edit", Style::default().fg(Color::DarkGray)),
        Span::raw("  "),
        Span::styled("d delete", Style::default().fg(Color::DarkGray)),
        Span::raw("  "),
        Span::styled("Tab switch", Style::default().fg(Color::DarkGray)),
        Span::raw("  "),
        Span::styled("? help", Style::default().fg(Color::DarkGray)),
    ])
}

fn handle_modal_key(app: &mut App, key: KeyEvent) -> Result<Action> {
    let mut modal = match app.modal.take() {
        Some(m) => m,
        None => return Ok(Action::None),
    };

    let mut close_modal = false;
    let mut status_to_set: Option<String> = None;

    match &mut modal {
        Modal::AddHost(form) => match (key.code, key.modifiers) {
            (KeyCode::Esc, _) => close_modal = true,
            (KeyCode::Tab, _) => form.next_field(),
            (KeyCode::BackTab, _) => form.prev_field(),
            (KeyCode::Backspace, _) => {
                form.active_mut().pop();
            }
            (KeyCode::Enter, _) => {
                if key.modifiers.contains(KeyModifiers::SHIFT) {
                    form.prev_field();
                } else if submit_host_form_inner(app, false, form) {
                    close_modal = true;
                    status_to_set = Some("host saved".to_string());
                }
            }
            (KeyCode::Up, _) => form.prev_field(),
            (KeyCode::Down, _) => form.next_field(),
            (KeyCode::Char(ch), _) => {
                if !key.modifiers.contains(KeyModifiers::CONTROL) {
                    form.active_mut().push(ch);
                }
            }
            _ => {}
        },
        Modal::EditHost(form) => match (key.code, key.modifiers) {
            (KeyCode::Esc, _) => close_modal = true,
            (KeyCode::Tab, _) => form.next_field(),
            (KeyCode::BackTab, _) => form.prev_field(),
            (KeyCode::Backspace, _) => {
                form.active_mut().pop();
            }
            (KeyCode::Enter, _) => {
                if key.modifiers.contains(KeyModifiers::SHIFT) {
                    form.prev_field();
                } else if submit_host_form_inner(app, true, form) {
                    close_modal = true;
                    status_to_set = Some("host updated".to_string());
                }
            }
            (KeyCode::Up, _) => form.prev_field(),
            (KeyCode::Down, _) => form.next_field(),
            (KeyCode::Char(ch), _) => {
                if !key.modifiers.contains(KeyModifiers::CONTROL) {
                    form.active_mut().push(ch);
                }
            }
            _ => {}
        },
        Modal::DeleteHost(confirm) => match (key.code, key.modifiers) {
            (KeyCode::Esc, _) => close_modal = true,
            (KeyCode::Char('n'), _) => close_modal = true,
            (KeyCode::Char('y'), _) | (KeyCode::Enter, _) => {
                if submit_delete_host_inner(app, confirm) {
                    close_modal = true;
                    status_to_set = Some("host deleted".to_string());
                }
            }
            _ => {}
        },
        Modal::AddCommand(form) => match (key.code, key.modifiers) {
            (KeyCode::Esc, _) => close_modal = true,
            (KeyCode::Tab, _) => form.next_field(),
            (KeyCode::BackTab, _) => form.prev_field(),
            (KeyCode::Backspace, _) => {
                form.active_mut().pop();
            }
            (KeyCode::Enter, _) => {
                if key.modifiers.contains(KeyModifiers::SHIFT) {
                    form.prev_field();
                } else if submit_command_form_inner(app, false, form) {
                    close_modal = true;
                    status_to_set = Some("command saved".to_string());
                }
            }
            (KeyCode::Up, _) => form.prev_field(),
            (KeyCode::Down, _) => form.next_field(),
            (KeyCode::Char(ch), _) => {
                if !key.modifiers.contains(KeyModifiers::CONTROL) {
                    form.active_mut().push(ch);
                }
            }
            _ => {}
        },
        Modal::EditCommand(form) => match (key.code, key.modifiers) {
            (KeyCode::Esc, _) => close_modal = true,
            (KeyCode::Tab, _) => form.next_field(),
            (KeyCode::BackTab, _) => form.prev_field(),
            (KeyCode::Backspace, _) => {
                form.active_mut().pop();
            }
            (KeyCode::Enter, _) => {
                if key.modifiers.contains(KeyModifiers::SHIFT) {
                    form.prev_field();
                } else if submit_command_form_inner(app, true, form) {
                    close_modal = true;
                    status_to_set = Some("command updated".to_string());
                }
            }
            (KeyCode::Up, _) => form.prev_field(),
            (KeyCode::Down, _) => form.next_field(),
            (KeyCode::Char(ch), _) => {
                if !key.modifiers.contains(KeyModifiers::CONTROL) {
                    form.active_mut().push(ch);
                }
            }
            _ => {}
        },
        Modal::DeleteCommand(confirm) => match (key.code, key.modifiers) {
            (KeyCode::Esc, _) => close_modal = true,
            (KeyCode::Char('n'), _) => close_modal = true,
            (KeyCode::Char('y'), _) | (KeyCode::Enter, _) => {
                if submit_delete_command_inner(app, confirm) {
                    close_modal = true;
                    status_to_set = Some("command deleted".to_string());
                }
            }
            _ => {}
        },
    }

    if close_modal {
        app.modal = None;
        if status_to_set.is_some() {
            app.selected = 0;
            app.status = status_to_set;
        }
    } else {
        app.modal = Some(modal);
    }
    Ok(Action::None)
}

fn submit_host_form_inner(app: &mut App, is_edit: bool, form: &mut HostForm) -> bool {
    let port = match form.port.trim() {
        "" => None,
        s => match s.parse::<u16>() {
            Ok(p) if p > 0 => Some(p),
            _ => {
                form.error = Some("Port must be a number between 1 and 65535".to_string());
                return false;
            }
        },
    };

    let identity_file = match form.identity_file.trim() {
        "" => None,
        s => Some(s.to_string()),
    };

    let tags: Vec<String> = form
        .tags
        .split(',')
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .collect();
    let tags = if tags.is_empty() { None } else { Some(tags) };

    let host = match crate::model::Host::new(
        form.name.trim().to_string(),
        form.host.trim().to_string(),
        form.user.trim().to_string(),
        port,
        identity_file,
        None,
        tags,
    ) {
        Ok(h) => h,
        Err(e) => {
            form.error = Some(e.to_string());
            return false;
        }
    };

    let mut host = host;
    if let Some(created_at) = form.created_at {
        host.created_at = created_at;
    }
    host.password_ref = form.password_ref.clone();

    if is_edit {
        let Some(old_name) = form.original_name.as_ref() else {
            form.error = Some("Internal error: missing original name".to_string());
            return false;
        };
        if host.name != *old_name && app.host_store.contains(&host.name) {
            form.error = Some(format!("Duplicate host name: {}", host.name));
            return false;
        }
        if app.host_store.remove(old_name).is_none() {
            form.error = Some(format!("Host not found: {}", old_name));
            return false;
        }
        if let Err(e) = app.host_store.add(host) {
            form.error = Some(e);
            return false;
        }
    } else if let Err(e) = app.host_store.add(host) {
        form.error = Some(e);
        return false;
    }

    if let Err(e) = app.host_store.save() {
        form.error = Some(e.to_string());
        return false;
    }
    if let Err(e) = app.host_store.reload() {
        form.error = Some(e.to_string());
        return false;
    }
    true
}

fn submit_command_form_inner(app: &mut App, is_edit: bool, form: &mut CommandForm) -> bool {
    let command = match crate::model::CommandPreset::new(
        form.name.trim().to_string(),
        form.cli.trim().to_string(),
    ) {
        Ok(c) => c,
        Err(e) => {
            form.error = Some(e.to_string());
            return false;
        }
    };

    let mut command = command;
    if let Some(created_at) = form.created_at {
        command.created_at = created_at;
    }

    if is_edit {
        let Some(old_name) = form.original_name.as_ref() else {
            form.error = Some("Internal error: missing original name".to_string());
            return false;
        };
        if command.name != *old_name && app.command_store.contains(&command.name) {
            form.error = Some(format!("Duplicate command name: {}", command.name));
            return false;
        }
        if app.command_store.remove(old_name).is_none() {
            form.error = Some(format!("Command not found: {}", old_name));
            return false;
        }
        if let Err(e) = app.command_store.add(command) {
            form.error = Some(e);
            return false;
        }
    } else if let Err(e) = app.command_store.add(command) {
        form.error = Some(e);
        return false;
    }

    if let Err(e) = app.command_store.save() {
        form.error = Some(e.to_string());
        return false;
    }
    if let Err(e) = app.command_store.reload() {
        form.error = Some(e.to_string());
        return false;
    }
    true
}

fn add_form_text(form: &HostForm) -> Text<'static> {
    let active = Style::default()
        .fg(Color::Cyan)
        .add_modifier(Modifier::BOLD);
    let label = Style::default().fg(Color::DarkGray);
    let value = Style::default().fg(Color::White);

    let mut lines = Vec::new();
    lines.push(Line::from(vec![
        Span::styled(
            "Tab",
            Style::default()
                .fg(Color::LightCyan)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(" next  "),
        Span::styled(
            "Shift-Tab",
            Style::default()
                .fg(Color::LightCyan)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(" prev  "),
        Span::styled(
            "Enter",
            Style::default()
                .fg(Color::LightCyan)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(" save  "),
        Span::styled(
            "Esc",
            Style::default()
                .fg(Color::LightCyan)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(" cancel"),
    ]));
    lines.push(Line::from(""));

    lines.extend(render_add_field(
        "Name",
        &form.name,
        form.field == AddField::Name,
        label,
        value,
        active,
    ));
    lines.extend(render_add_field(
        "Host",
        &form.host,
        form.field == AddField::Host,
        label,
        value,
        active,
    ));
    lines.extend(render_add_field(
        "User",
        &form.user,
        form.field == AddField::User,
        label,
        value,
        active,
    ));
    lines.extend(render_add_field(
        "Port",
        &form.port,
        form.field == AddField::Port,
        label,
        value,
        active,
    ));
    lines.extend(render_add_field(
        "Identity File",
        &form.identity_file,
        form.field == AddField::IdentityFile,
        label,
        value,
        active,
    ));
    lines.extend(render_add_field(
        "Tags",
        &form.tags,
        form.field == AddField::Tags,
        label,
        value,
        active,
    ));

    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::styled("Active: ", Style::default().fg(Color::DarkGray)),
        Span::styled(form.active_label().to_string(), active),
        Span::styled(
            "   Tags are comma-separated",
            Style::default().fg(Color::DarkGray),
        ),
    ]));

    if let Some(err) = &form.error {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            err.clone(),
            Style::default()
                .fg(Color::LightRed)
                .add_modifier(Modifier::BOLD),
        )));
    }
    Text::from(lines)
}

fn render_host_form(f: &mut ratatui::Frame<'_>, area: Rect, form: &HostForm, title: &str) {
    let popup = centered_rect(78, 78, area);
    f.render_widget(Clear, popup);
    let form_ui = Paragraph::new(add_form_text(form))
        .wrap(Wrap { trim: false })
        .block(
            Block::default()
                .title(Span::styled(
                    title,
                    Style::default()
                        .fg(Color::LightCyan)
                        .add_modifier(Modifier::BOLD),
                ))
                .borders(Borders::ALL)
                .border_style(Style::default().fg(Color::Cyan))
                .padding(Padding::new(1, 1, 0, 0)),
        );
    f.render_widget(form_ui, popup);
}

fn command_form_text(form: &CommandForm) -> Text<'static> {
    let active = Style::default()
        .fg(Color::Cyan)
        .add_modifier(Modifier::BOLD);
    let label = Style::default().fg(Color::DarkGray);
    let value = Style::default().fg(Color::White);

    let mut lines = Vec::new();
    lines.push(Line::from(vec![
        Span::styled(
            "Tab",
            Style::default()
                .fg(Color::LightCyan)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(" next  "),
        Span::styled(
            "Shift-Tab",
            Style::default()
                .fg(Color::LightCyan)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(" prev  "),
        Span::styled(
            "Enter",
            Style::default()
                .fg(Color::LightCyan)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(" save  "),
        Span::styled(
            "Esc",
            Style::default()
                .fg(Color::LightCyan)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(" cancel"),
    ]));
    lines.push(Line::from(""));

    lines.extend(render_add_field(
        "Name",
        &form.name,
        form.field == CommandField::Name,
        label,
        value,
        active,
    ));
    lines.extend(render_add_field(
        "CLI",
        &form.cli,
        form.field == CommandField::Cli,
        label,
        value,
        active,
    ));

    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::styled("Active: ", Style::default().fg(Color::DarkGray)),
        Span::styled(form.active_label().to_string(), active),
    ]));

    if let Some(err) = &form.error {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            err.clone(),
            Style::default()
                .fg(Color::LightRed)
                .add_modifier(Modifier::BOLD),
        )));
    }
    Text::from(lines)
}

fn render_command_form(f: &mut ratatui::Frame<'_>, area: Rect, form: &CommandForm, title: &str) {
    let popup = centered_rect(78, 55, area);
    f.render_widget(Clear, popup);
    let form_ui = Paragraph::new(command_form_text(form))
        .wrap(Wrap { trim: false })
        .block(
            Block::default()
                .title(Span::styled(
                    title,
                    Style::default()
                        .fg(Color::LightCyan)
                        .add_modifier(Modifier::BOLD),
                ))
                .borders(Borders::ALL)
                .border_style(Style::default().fg(Color::Cyan))
                .padding(Padding::new(1, 1, 0, 0)),
        );
    f.render_widget(form_ui, popup);
}

fn render_delete_confirm(
    f: &mut ratatui::Frame<'_>,
    area: Rect,
    confirm: &DeleteConfirm,
    title: &str,
    prompt: &str,
) {
    let popup = centered_rect(60, 30, area);
    f.render_widget(Clear, popup);
    let text = delete_confirm_text(confirm, prompt);
    let ui = Paragraph::new(text).wrap(Wrap { trim: false }).block(
        Block::default()
            .title(Span::styled(
                title,
                Style::default()
                    .fg(Color::LightRed)
                    .add_modifier(Modifier::BOLD),
            ))
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Color::LightRed))
            .padding(Padding::new(1, 1, 0, 0)),
    );
    f.render_widget(ui, popup);
}

fn delete_confirm_text(confirm: &DeleteConfirm, prompt: &str) -> Text<'static> {
    let mut lines = vec![
        Line::from(prompt.to_string()),
        Line::from(""),
        Line::from(vec![Span::styled(
            confirm.name.clone(),
            Style::default()
                .fg(Color::White)
                .add_modifier(Modifier::BOLD),
        )]),
        Line::from(""),
        Line::from(vec![
            Span::styled(
                "y",
                Style::default()
                    .fg(Color::LightGreen)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw(" confirm   "),
            Span::styled(
                "n",
                Style::default()
                    .fg(Color::LightYellow)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw(" cancel   "),
            Span::styled(
                "Esc",
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw(" close"),
        ]),
    ];
    if let Some(err) = &confirm.error {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            err.clone(),
            Style::default()
                .fg(Color::LightRed)
                .add_modifier(Modifier::BOLD),
        )));
    }
    Text::from(lines)
}

fn submit_delete_host_inner(app: &mut App, confirm: &mut DeleteConfirm) -> bool {
    if app.host_store.remove(&confirm.name).is_none() {
        confirm.error = Some(format!("Host not found: {}", confirm.name));
        return false;
    }
    if let Err(e) = app.host_store.save() {
        confirm.error = Some(e.to_string());
        return false;
    }
    if let Err(e) = app.host_store.reload() {
        confirm.error = Some(e.to_string());
        return false;
    }
    true
}

fn submit_delete_command_inner(app: &mut App, confirm: &mut DeleteConfirm) -> bool {
    if app.command_store.remove(&confirm.name).is_none() {
        confirm.error = Some(format!("Command not found: {}", confirm.name));
        return false;
    }
    if let Err(e) = app.command_store.save() {
        confirm.error = Some(e.to_string());
        return false;
    }
    if let Err(e) = app.command_store.reload() {
        confirm.error = Some(e.to_string());
        return false;
    }
    true
}

fn render_add_field(
    name: &'static str,
    val: &str,
    is_active: bool,
    label_style: Style,
    value_style: Style,
    active_style: Style,
) -> Vec<Line<'static>> {
    let prefix = if is_active { "> " } else { "  " };
    let value = if val.is_empty() { "" } else { val };
    let label = if is_active {
        Span::styled(format!("{name}:"), active_style)
    } else {
        Span::styled(format!("{name}:"), label_style)
    };
    let value = Span::styled(value.to_string(), value_style);
    vec![Line::from(vec![
        Span::raw(prefix),
        label,
        Span::raw(" "),
        value,
    ])]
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
