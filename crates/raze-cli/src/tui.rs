//! `raze tui`: a keyboard-only terminal UI for the core flow.
//!
//! Apps tab: type to filter, ↑/↓ to move, Enter to scan leftovers. In the leftover view, Space
//! toggles, `d` cycles depth, `u` runs the vendor uninstaller first, `r` removes the selection
//! (backed up, undoable). Tab switches to Startup and Stats. Esc goes back, `q`/Ctrl+C quits.

use std::time::Duration;

use anyhow::Result;
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use ratatui::layout::{Constraint, Layout};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, List, ListItem, ListState, Paragraph, Tabs};
use ratatui::{DefaultTerminal, Frame};
use raze_core::leftover::Leftover;
use raze_core::model::{Depth, InstalledApp};
use raze_core::report::human_bytes;
use raze_win::apps::{self, ListOptions};
use raze_win::quarantine::Disposal;
use raze_win::{ops, startup, sys, uninstall};

/// `L("English", "Türkçe")`: picks the Windows display language once.
#[allow(non_snake_case)]
fn L(en: &'static str, tr: &'static str) -> &'static str {
    static TR: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *TR.get_or_init(sys::is_turkish) {
        tr
    } else {
        en
    }
}

const ACCENT: Color = Color::Rgb(251, 146, 60);

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Apps,
    Startup,
    Stats,
}

enum View {
    List,
    Leftovers {
        app: Box<InstalledApp>,
        items: Vec<Leftover>,
        state: ListState,
        depth: Depth,
    },
}

struct App {
    tab: Tab,
    apps: Vec<InstalledApp>,
    filter: String,
    state: ListState,
    view: View,
    status: String,
    autoruns: Vec<startup::Autorun>,
    startup_state: ListState,
}

impl App {
    fn filtered(&self) -> Vec<&InstalledApp> {
        let q = self.filter.to_lowercase();
        self.apps
            .iter()
            .filter(|a| {
                q.is_empty()
                    || a.name.to_lowercase().contains(&q)
                    || a.publisher
                        .as_deref()
                        .unwrap_or("")
                        .to_lowercase()
                        .contains(&q)
            })
            .collect()
    }
}

pub fn run() -> Result<()> {
    eprintln!(
        "{}",
        L("Reading installed apps...", "Yüklü uygulamalar okunuyor...")
    );
    let apps = apps::list(ListOptions::default());
    let mut state = ListState::default();
    state.select(Some(0));
    let mut app = App {
        tab: Tab::Apps,
        apps,
        filter: String::new(),
        state,
        view: View::List,
        status: L(
            "Type to search · Enter scan · Tab switch · Esc back · Ctrl+C quit",
            "Aramak için yazın · Enter tara · Tab sekme · Esc geri · Ctrl+C çıkış",
        )
        .into(),
        autoruns: Vec::new(),
        startup_state: ListState::default(),
    };
    let mut terminal = ratatui::init();
    let r = event_loop(&mut terminal, &mut app);
    ratatui::restore();
    r
}

fn event_loop(terminal: &mut DefaultTerminal, app: &mut App) -> Result<()> {
    loop {
        terminal.draw(|f| draw(f, app))?;
        if !event::poll(Duration::from_millis(250))? {
            continue;
        }
        let Event::Key(key) = event::read()? else {
            continue;
        };
        if key.kind != KeyEventKind::Press {
            continue;
        }
        if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
            return Ok(());
        }
        if key.code == KeyCode::Tab {
            app.tab = match app.tab {
                Tab::Apps => Tab::Startup,
                Tab::Startup => Tab::Stats,
                Tab::Stats => Tab::Apps,
            };
            if app.tab == Tab::Startup && app.autoruns.is_empty() {
                app.autoruns = startup::list();
                app.startup_state.select(Some(0));
            }
            continue;
        }
        match app.tab {
            Tab::Apps => {
                if apps_key(app, key.code, terminal)? {
                    return Ok(());
                }
            }
            Tab::Startup => match key.code {
                KeyCode::Char('q') | KeyCode::Esc => return Ok(()),
                KeyCode::Down => move_sel(&mut app.startup_state, app.autoruns.len(), 1),
                KeyCode::Up => move_sel(&mut app.startup_state, app.autoruns.len(), -1),
                KeyCode::Char(' ') => {
                    if let Some(i) = app.startup_state.selected() {
                        if let Some(a) = app.autoruns.get_mut(i) {
                            let on = !a.entry.enabled;
                            app.status = match startup::set_enabled(&a.entry, on) {
                                Ok(()) => {
                                    a.entry.enabled = on;
                                    format!(
                                        "{} {}",
                                        if on {
                                            L("Enabled", "Açıldı:")
                                        } else {
                                            L("Disabled", "Kapatıldı:")
                                        },
                                        a.entry.name
                                    )
                                }
                                Err(e) => format!(
                                    "{} {}: {e}",
                                    L("Could not change", "Değiştirilemedi:"),
                                    a.entry.name
                                ),
                            };
                        }
                    }
                }
                _ => {}
            },
            Tab::Stats => {
                if matches!(key.code, KeyCode::Char('q') | KeyCode::Esc) {
                    return Ok(());
                }
            }
        }
    }
}

fn move_sel(s: &mut ListState, len: usize, delta: i32) {
    if len == 0 {
        s.select(None);
        return;
    }
    let cur = s.selected().unwrap_or(0) as i32;
    s.select(Some((cur + delta).clamp(0, len as i32 - 1) as usize));
}

/// Returns true to quit.
fn apps_key(app: &mut App, code: KeyCode, terminal: &mut DefaultTerminal) -> Result<bool> {
    match &mut app.view {
        View::List => {
            match code {
                KeyCode::Esc if app.filter.is_empty() => return Ok(true),
                KeyCode::Esc => app.filter.clear(),
                KeyCode::Backspace => {
                    app.filter.pop();
                    app.state.select(Some(0));
                }
                KeyCode::Down => {
                    let n = app.filtered().len();
                    move_sel(&mut app.state, n, 1)
                }
                KeyCode::Up => {
                    let n = app.filtered().len();
                    move_sel(&mut app.state, n, -1)
                }
                KeyCode::PageDown => {
                    let n = app.filtered().len();
                    move_sel(&mut app.state, n, 15)
                }
                KeyCode::PageUp => {
                    let n = app.filtered().len();
                    move_sel(&mut app.state, n, -15)
                }
                KeyCode::Enter => {
                    let Some(target) = app
                        .state
                        .selected()
                        .and_then(|i| app.filtered().get(i).map(|a| (*a).clone()))
                    else {
                        return Ok(false);
                    };
                    app.status = format!(
                        "{} {}...",
                        L("Scanning leftovers of", "Kalıntılar taranıyor:"),
                        target.name
                    );
                    terminal.draw(|f| draw(f, app))?;
                    let depth = Depth::Moderate;
                    let items = ops::scan(&target, &app.apps, depth, false);
                    let mut st = ListState::default();
                    st.select(Some(0));
                    app.status = format!("{} {}", items.len(), L("item(s). Space toggle · d depth · u run uninstaller · r remove · Esc back", "öğe. Boşluk seç · d derinlik · u kaldırıcıyı çalıştır · r sil · Esc geri"));
                    app.view = View::Leftovers {
                        app: Box::new(target),
                        items,
                        state: st,
                        depth,
                    };
                }
                KeyCode::Char(c) => {
                    app.filter.push(c);
                    app.state.select(Some(0));
                }
                _ => {}
            }
        }
        View::Leftovers {
            app: target,
            items,
            state,
            depth,
        } => match code {
            KeyCode::Esc => app.view = View::List,
            KeyCode::Char('q') => return Ok(true),
            KeyCode::Down => move_sel(state, items.len(), 1),
            KeyCode::Up => move_sel(state, items.len(), -1),
            KeyCode::Char(' ') => {
                if let Some(l) = state.selected().and_then(|i| items.get_mut(i)) {
                    l.selected = !l.selected;
                }
            }
            KeyCode::Char('d') => {
                *depth = match depth {
                    Depth::Safe => Depth::Moderate,
                    Depth::Moderate => Depth::Advanced,
                    Depth::Advanced => Depth::Safe,
                };
                *items = ops::scan(target, &app.apps, *depth, false);
                state.select(Some(0));
                app.status = format!("{:?}: {} {}", depth, items.len(), L("item(s)", "öğe"));
            }
            KeyCode::Char('u') => {
                ratatui::restore();
                let res = uninstall::run(
                    target,
                    uninstall::Mode::Interactive,
                    Duration::from_secs(120),
                );
                *terminal = ratatui::init();
                app.status = match res {
                    Ok(o) => format!(
                        "{} ({}). {}",
                        L("Uninstaller exited", "Kaldırıcı kapandı"),
                        o.exit_code.map(|c| c.to_string()).unwrap_or("-".into()),
                        L("Rescanning…", "Yeniden taranıyor…")
                    ),
                    Err(e) => format!("{}: {e}", L("Uninstaller", "Kaldırıcı")),
                };
                *items = ops::scan(target, &app.apps, *depth, false);
            }
            KeyCode::Char('r') => {
                let journal = ops::open_journal()?;
                let opts = ops::RemoveOptions {
                    disposal: Disposal::Backup,
                    dry_run: false,
                    restore_point: sys::is_elevated(),
                };
                let r = ops::remove_leftovers(&journal, "uninstall", target, items, *depth, &opts)?;
                app.status = format!(
                    "{} {} · {} {} · {}: raze undo {}",
                    L("Removed", "Silinen:"),
                    r.report.totals.removed,
                    L("failed", "başarısız:"),
                    r.report.totals.failed,
                    L("Undo", "Geri al"),
                    r.operation_id
                );
                *items = ops::scan(target, &app.apps, *depth, false);
                state.select(Some(0));
            }
            _ => {}
        },
    }
    Ok(false)
}

fn draw(f: &mut Frame, app: &mut App) {
    let [top, body, foot] = Layout::vertical([
        Constraint::Length(2),
        Constraint::Min(0),
        Constraint::Length(1),
    ])
    .areas(f.area());
    let titles = [
        L("Apps", "Uygulamalar"),
        L("Startup", "Başlangıç"),
        L("Stats", "İstatistik"),
    ];
    let idx = match app.tab {
        Tab::Apps => 0,
        Tab::Startup => 1,
        Tab::Stats => 2,
    };
    let tabs = Tabs::new(titles)
        .select(idx)
        .highlight_style(Style::default().fg(ACCENT).add_modifier(Modifier::BOLD))
        .block(
            Block::default()
                .borders(Borders::BOTTOM)
                .title(Span::styled(" raze ", Style::default().fg(ACCENT).bold())),
        );
    f.render_widget(tabs, top);
    f.render_widget(Paragraph::new(app.status.clone()).dim(), foot);

    match app.tab {
        Tab::Apps => draw_apps(f, app, body),
        Tab::Startup => {
            let items: Vec<ListItem> = app
                .autoruns
                .iter()
                .map(|a| {
                    ListItem::new(Line::from(vec![
                        Span::raw(if a.entry.enabled { "● " } else { "○ " }),
                        Span::raw(format!("{:<40}", truncate(&a.entry.name, 40))),
                        Span::styled(
                            format!("{:>6} ms  ", a.impact.est_ms),
                            Style::default().fg(ACCENT),
                        ),
                        Span::raw(truncate(&a.entry.command, 80)).dim(),
                    ]))
                })
                .collect();
            let list = List::new(items)
                .block(
                    Block::default()
                        .title(L(
                            " Startup · Space toggles ",
                            " Başlangıç · Boşluk aç/kapat ",
                        ))
                        .borders(Borders::NONE),
                )
                .highlight_style(Style::default().add_modifier(Modifier::REVERSED));
            f.render_stateful_widget(list, body, &mut app.startup_state);
        }
        Tab::Stats => {
            let text = match ops::open_journal().and_then(|j| j.space_stats()) {
                Ok(s) => {
                    let mut lines = vec![
                        Line::from(Span::styled(
                            human_bytes(s.lifetime_bytes),
                            Style::default().fg(ACCENT).bold(),
                        )),
                        Line::from(format!(
                            "{} {} · {} {}",
                            s.operations,
                            L("operation(s)", "işlem"),
                            s.items_removed,
                            L("item(s) removed", "öğe silindi")
                        )),
                        Line::from(""),
                    ];
                    for (name, b) in s.by_app.iter().take(15) {
                        lines.push(Line::from(format!(
                            "{:<40} {:>10}",
                            truncate(name, 40),
                            human_bytes(*b)
                        )));
                    }
                    lines
                }
                Err(e) => vec![Line::from(format!(
                    "{}: {e}",
                    L("journal unavailable", "geçmiş okunamadı")
                ))],
            };
            f.render_widget(Paragraph::new(text), body);
        }
    }
}

fn draw_apps(f: &mut Frame, app: &mut App, area: ratatui::layout::Rect) {
    match &mut app.view {
        View::List => {
            let [search, list_area] =
                Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(area);
            let shown = {
                let q = app.filter.to_lowercase();
                app.apps
                    .iter()
                    .filter(|a| {
                        q.is_empty()
                            || a.name.to_lowercase().contains(&q)
                            || a.publisher
                                .as_deref()
                                .unwrap_or("")
                                .to_lowercase()
                                .contains(&q)
                    })
                    .map(|a| {
                        ListItem::new(Line::from(vec![
                            Span::raw(format!("{:<46}", truncate(&a.name, 46))),
                            Span::raw(format!(
                                "{:<16}",
                                truncate(a.version.as_deref().unwrap_or(""), 15)
                            ))
                            .dim(),
                            Span::raw(format!(
                                "{:<26}",
                                truncate(a.publisher.as_deref().unwrap_or(""), 25)
                            )),
                            Span::raw(format!(
                                "{:>10}",
                                a.size_bytes.map(human_bytes).unwrap_or_default()
                            ))
                            .dim(),
                            Span::raw(format!("  {}", a.source.label())).dim(),
                        ]))
                    })
                    .collect::<Vec<_>>()
            };
            let n = shown.len();
            f.render_widget(
                Paragraph::new(Line::from(vec![
                    Span::styled(L("search ", "ara "), Style::default().fg(ACCENT)),
                    Span::raw(app.filter.clone()),
                    Span::raw("▏"),
                ])),
                search,
            );
            let list = List::new(shown)
                .block(Block::default().title(format!(" {n} {} ", L("apps", "uygulama"))))
                .highlight_style(Style::default().add_modifier(Modifier::REVERSED));
            f.render_stateful_widget(list, list_area, &mut app.state);
        }
        View::Leftovers {
            app: target,
            items,
            state,
            depth,
        } => {
            let sel: u64 = items
                .iter()
                .filter(|l| l.selected)
                .map(|l| l.size_bytes)
                .sum();
            let rows: Vec<ListItem> = items
                .iter()
                .map(|l| {
                    let conf_style = if l.confidence >= 85 {
                        Style::default().fg(ACCENT)
                    } else {
                        Style::default().dim()
                    };
                    ListItem::new(Line::from(vec![
                        Span::raw(if l.selected { "[x] " } else { "[ ] " }),
                        Span::styled(format!("{:>3}% ", l.confidence), conf_style),
                        Span::raw(format!("{:<14}", format!("{:?}", l.kind))).dim(),
                        Span::raw(format!(
                            "{:>9}  ",
                            if l.size_bytes > 0 {
                                human_bytes(l.size_bytes)
                            } else {
                                String::new()
                            }
                        )),
                        Span::raw(match &l.value {
                            Some(v) => format!("{} → {v}", l.path),
                            None => l.path.clone(),
                        }),
                    ]))
                })
                .collect();
            let [list_area, why] =
                Layout::vertical([Constraint::Min(0), Constraint::Length(3)]).areas(area);
            let list = List::new(rows)
                .block(
                    Block::default()
                        .title(format!(
                            " {} · {:?} · {} selected ",
                            target.name,
                            depth,
                            human_bytes(sel)
                        ))
                        .borders(Borders::TOP),
                )
                .highlight_style(Style::default().add_modifier(Modifier::REVERSED));
            f.render_stateful_widget(list, list_area, state);
            let reasons = state
                .selected()
                .and_then(|i| items.get(i))
                .map(|l| l.reasons.join(" · "))
                .unwrap_or_default();
            f.render_widget(
                Paragraph::new(reasons)
                    .block(
                        Block::default()
                            .borders(Borders::TOP)
                            .title(L(" why ", " neden ")),
                    )
                    .dim(),
                why,
            );
        }
    }
}

fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        let mut t: String = s.chars().take(n.saturating_sub(1)).collect();
        t.push('…');
        t
    }
}
