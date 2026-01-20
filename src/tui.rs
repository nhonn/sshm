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
    layout::{Constraint, Direction, Layout},
    style::{Modifier, Style},
    text::Line,
    widgets::{Block, Borders, List, ListItem, ListState, Paragraph},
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
                .constraints([Constraint::Length(3), Constraint::Min(1)])
                .split(area);

            let search_line = match app.input_mode {
                InputMode::Normal => format!("Press / to search   Query: {}", app.search),
                InputMode::Search => format!("/{}", app.search),
            };
            let search = Paragraph::new(Line::from(search_line))
                .block(Block::default().title("Search").borders(Borders::ALL));
            f.render_widget(search, chunks[0]);

            let items: Vec<ListItem> = hosts
                .iter()
                .map(|h| {
                    let tags = h
                        .tags
                        .as_ref()
                        .map(|t| format!(" ({})", t.join(", ")))
                        .unwrap_or_default();
                    ListItem::new(format!("{}{}", h.name, tags))
                })
                .collect();

            let list = List::new(items)
                .block(Block::default().title("Hosts").borders(Borders::ALL))
                .highlight_style(Style::default().add_modifier(Modifier::REVERSED))
                .highlight_symbol("▶ ");
            f.render_stateful_widget(list, chunks[1], &mut app.list_state);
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
                        res?;
                    }
                }
            }
        }
    }
}

fn handle_key(app: &mut App, key: KeyEvent, hosts: &[crate::model::Host]) -> Result<Action> {
    match (key.code, key.modifiers) {
        (KeyCode::Esc, _) => return Ok(Action::Exit),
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
