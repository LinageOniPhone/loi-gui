//! The shell: a full-height sidebar, the work in the middle, and the phone.
//!
//! Two layouts over one `AppState`. Guided asks one question at a time and
//! its sidebar is the journey, with every answer so far written on it.
//! Advanced is a workbench: the target is always editable in the sidebar,
//! images, flash and boot sit side by side as a pipeline, and the log gets
//! the room. The DFU coach shows up in either one only on Flash and Boot, and
//! only while DFU mode is the next thing to do; everywhere else the phone is
//! one still line in the sidebar.

use loi_cli::lineage::Rom;
use rune::{Beat, Color, Cx, El, Icon, Sequence, Spring, Transition, Tx, col, el, icon, row, text};
use rune_kit::{CopyButton, Kit, SegmentedControl};
use rune_theme_opencode::icons;

use crate::install_tab::{self, Focus, Task};
use crate::phone_art::{Buttons, Screen, phone};
use crate::space::{FlashStage, Room};
use crate::state::{
    AppState, Board, BuildSource, Images, Mode, RootChoice, Stock, WizardStep, rom_flag, rom_label,
};
use crate::style::{self, Tone};
use crate::{build_tab, coach_view, download_tab};

/// `AppSpec::poll`: keeps the coach on the clock and on the phone's state
/// while it is on screen or a task has the phone, and at rest otherwise.
pub fn poll(s: &mut AppState, _: f64, tx: &mut Tx) -> bool {
    let (link, busy, before) = (s.link(), s.busy(), s.coach.seconds_left());
    let coaching = coaching(s);
    s.coach.attend(coaching);
    let moved = if coaching || busy {
        s.coach.tick(tx.clock(), link, busy)
    } else {
        s.coach.rest(tx.clock())
    };
    if moved {
        // No input caused this, so Rune would land it without motion.
        tx.animated();
    }
    if s.coach.is_timed() {
        tx.wake_at(tx.clock() + 1.0 / 60.0);
    }
    moved || s.coach.seconds_left() != before
}

/// Whether getting into DFU is what the screen is about.
fn coaching(s: &AppState) -> bool {
    let step = match s.mode {
        Mode::Beginner => s.wizard_step,
        Mode::Advanced => s.advanced_step,
    };
    let task = match step {
        WizardStep::Flash => Task::Flash,
        WizardStep::Boot => Task::Boot,
        _ => return false,
    };
    install_tab::focus(s, task) == Focus::Coach
}

/// Content that arrives with the step it belongs to.
fn arriving(e: El, key: String) -> El {
    e.key(key)
        .transition(Transition::offset(0.0, 14.0).combined(Transition::opacity()))
}

// Choices, shared by both layouts.

fn pick_board(s: &mut AppState, i: usize) {
    let board = [Board::D221, Board::D22][i];
    if board != s.board && !s.flash.running {
        // Another phone: what was said or found about the last one is moot.
        s.room = Room::default();
    }
    s.board = board;
}

fn pick_rom(s: &mut AppState, i: usize) {
    s.rom = [Rom::Lineage, Rom::Evolutionx][i];
}

fn pick_root(s: &mut AppState, i: usize) {
    s.root = [RootChoice::None, RootChoice::Kernelsu, RootChoice::Magisk][i];
}

fn pick_source(s: &mut AppState, i: usize) {
    s.source = [BuildSource::Build, BuildSource::Download][i];
    if s.source == BuildSource::Download {
        // Picking it is asking for the list; don't make them ask twice.
        download_tab::fetch_releases(s);
    }
}

// The sidebar.

fn brand(k: &Kit) -> El {
    row()
        .key("brand")
        .gap(11.0)
        .center_y()
        .child(
            el().size(32.0, 32.0)
                .radius(k.radius.md)
                .center()
                .fill(k.c.layer_02)
                .border(1.0, k.c.border_base)
                // The phone, its notch, and the arrow going in.
                .child(icon(&MARK, 18.0).color(k.c.text_base)),
        )
        .child(
            col()
                .child(
                    text("LinageOniPhone")
                        .font(style::HEADING)
                        .color(k.c.text_base)
                        .key("app-title"),
                )
                .child(
                    text("Android for iPhone X")
                        .font(style::SMALL)
                        .color(k.c.text_faint),
                ),
        )
}

static MARK: Icon = Icon {
    name: "loi-mark",
    view: 20.0,
    body: r#"<path d="M5.5 2.5h2l.6 1.2h3.8l.6-1.2h2a1.5 1.5 0 0 1 1.5 1.5v12a1.5 1.5 0 0 1-1.5 1.5h-9A1.5 1.5 0 0 1 4 16V4a1.5 1.5 0 0 1 1.5-1.5Z M10 7v6 M7.5 10.8 10 13.3l2.5-2.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

fn mode_switch(s: &AppState, k: &Kit) -> El {
    SegmentedControl::new(
        &["Guided", "Advanced"],
        Some((s.mode == Mode::Advanced) as usize),
    )
    .key("mode-toggle")
    .label("How much to show")
    .segment_key(0, "mode-guided")
    .segment_key(1, "mode-advanced")
    .fit()
    .on_pick(|s: &mut AppState, i, _: &mut Tx| {
        s.mode = if i == 0 {
            Mode::Beginner
        } else {
            Mode::Advanced
        };
    })
    .build(k)
    .w_full()
}

fn workspace_line(s: &AppState, k: &Kit) -> El {
    let (tone, label) = match &s.workspace {
        Some(path) => (
            k.c.text_faint,
            path.file_name().map_or_else(
                || path.display().to_string(),
                |n| n.to_string_lossy().into_owned(),
            ),
        ),
        None => (Tone::Warn.color(), "No loi-workspace found".to_owned()),
    };
    let e = row()
        .key("workspace")
        .w_full()
        .gap(8.0)
        .center_y()
        .child(icon(&icons::FOLDER, 14.0).color(tone))
        .child(
            text(label)
                .font(style::SMALL)
                .color(tone)
                .grow(1.0)
                .shrink()
                .truncate(),
        );
    match &s.workspace {
        Some(path) => e.help(path.display().to_string()),
        None => e.help("Start loi-gui from inside a loi-workspace checkout."),
    }
}

const SIDEBAR_W: f32 = 272.0;

fn sidebar(s: &AppState, k: &Kit, middle: El) -> El {
    col()
        .key("sidebar")
        .w(SIDEBAR_W)
        .h_full()
        .min_h(0.0)
        .px(16.0)
        .pt(22.0)
        .pb(18.0)
        .gap(26.0)
        .fill(k.c.bg_deep)
        .border_sides([0.0, 1.0, 0.0, 0.0], k.c.border_muted)
        .child(brand(k))
        .child(
            col()
                .key("sidebar-middle")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .child(middle),
        )
        .child(
            col()
                .w_full()
                .gap(10.0)
                .child(coach_view::line(s, k))
                .child(workspace_line(s, k)),
        )
        .child(mode_switch(s, k))
}

/// What has been decided at a step, for the sidebar.
fn answer(s: &AppState, step: WizardStep) -> String {
    match step {
        WizardStep::Board => format!("iPhone X, {}", s.board.id()),
        WizardStep::Rom => rom_label(s.rom).into(),
        WizardStep::Root => s.root.label().into(),
        WizardStep::Source => match (s.source, s.stock()) {
            _ if s.build.running => "Building".into(),
            _ if s.download.running => "Downloading".into(),
            (_, Stock::Ready | Stock::Unmarked) => "Ready".into(),
            (BuildSource::Build, _) => "Build here".into(),
            (BuildSource::Download, _) => "Download".into(),
        },
        WizardStep::Flash => match &s.flash {
            t if t.running && s.flash_stage == FlashStage::Check => "Checking space".into(),
            t if t.running => "Flashing".into(),
            _ if matches!(s.room, Room::Short { .. }) => "Needs space".into(),
            t if t.error.is_some() => "Stopped".into(),
            t if t.done => "Done".into(),
            _ => format!("Write {}", rom_label(s.rom)),
        },
        WizardStep::Boot => match &s.boot {
            t if t.running => "Booting".into(),
            t if t.error.is_some() => "Stopped".into(),
            t if t.done => "Started".into(),
            _ => "Start Android".into(),
        },
    }
}

/// The journey: where you are, what you chose, what's left. Earlier steps
/// can be pressed to go back.
fn journey(s: &AppState, k: &Kit, window_h: f32) -> El {
    const ITEM: f32 = 52.0;
    // Spread down the sidebar instead of bunching at the top.
    let row_h = ((window_h - 250.0) / WizardStep::ALL.len() as f32).clamp(56.0, 84.0);
    let now = s.wizard_step.index();
    let list = WizardStep::ALL.iter().enumerate().map(|(i, &step)| {
        let (done, here) = (i < now, i == now);
        let badge = el()
            .key("badge")
            .size(26.0, 26.0)
            .radius(13.0)
            .center()
            .motion(Spring::SNAPPY);
        let badge = if done {
            badge
                .fill(k.c.layer_02)
                .border(1.0, k.c.border_base)
                .child(icon(&icons::CHECK, 15.0).color(k.c.text_accent))
        } else if here {
            badge.fill(k.c.bg_accent).child(
                text((i + 1).to_string())
                    .font(style::SMALL_STRONG)
                    .color(Color::WHITE),
            )
        } else {
            badge.fill(k.c.bg_base).border(1.0, k.c.border_base).child(
                text((i + 1).to_string())
                    .font(style::SMALL_STRONG)
                    .color(k.c.text_faint),
            )
        };
        let mut words =
            col()
                .shrink()
                .grow(1.0)
                .child(text(step.rail_label()).font(style::LABEL).color(if here {
                    k.c.text_base
                } else if done {
                    k.c.text_muted
                } else {
                    k.c.text_faint
                }));
        // Questions not reached yet have no answer to show.
        if i <= now || i >= WizardStep::Flash.index() {
            words = words.child(
                text(answer(s, step))
                    .font(style::SMALL)
                    .color(if here {
                        k.c.text_accent
                    } else {
                        k.c.text_faint
                    })
                    .truncate(),
            );
        }
        let e = row()
            .key(format!("journey-{}", step.rail_label()))
            .absolute(0.0, i as f32 * row_h)
            .w_full()
            .h(ITEM)
            .px(10.0)
            .gap(12.0)
            .center_y()
            .radius(k.radius.md)
            .child(badge)
            .child(words);
        if done {
            style::focusable(k, e)
                .role("button")
                .label(format!("Back to {}", step.rail_label()))
                .hover(k.c.hover)
                .on_press(move |s: &mut AppState| s.wizard_step = step)
        } else {
            e
        }
    });
    let x = 10.0 + 13.0 - 1.0;
    let first = ITEM / 2.0;
    el().key("journey")
        .w_full()
        .h(row_h * WizardStep::ALL.len() as f32)
        // One highlight that slides from step to step.
        .child(
            el().key("journey-here")
                .absolute(0.0, now as f32 * row_h)
                .w_full()
                .h(ITEM)
                .radius(k.radius.md)
                .fill(k.c.layer_01)
                .motion(Spring::SNAPPY),
        )
        .child(
            el().key("journey-track")
                .absolute(x, first)
                .size(2.0, row_h * (WizardStep::ALL.len() - 1) as f32)
                .fill(k.c.border_muted),
        )
        .child(
            el().key("journey-line")
                .absolute(x, first)
                .size(2.0, row_h * now as f32)
                .fill(k.c.bg_accent)
                .motion(Spring::SNAPPY),
        )
        .children(list)
}

// Guided.

/// A tall card with a picture, for picking between two things.
#[allow(clippy::too_many_arguments)]
fn picture_card(
    k: &Kit,
    key: String,
    picture: El,
    title: &str,
    tag: Option<El>,
    detail: &str,
    facts: &[(&str, &str)],
    selected: bool,
) -> El {
    let mut head = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(text(title).font(style::HEADING).color(k.c.text_base));
    if let Some(tag) = tag {
        head = head.child(tag);
    }
    let facts = col()
        .w_full()
        .gap(5.0)
        .children(facts.iter().map(|(name, value)| {
            row()
                .w_full()
                .child(
                    text(*name)
                        .font(style::SMALL)
                        .color(k.c.text_faint)
                        .grow(1.0),
                )
                .child(text(*value).font(style::SMALL_STRONG).color(k.c.text_muted))
        }));
    let content = col()
        .grow(1.0)
        .w(0.0)
        .h_full()
        .min_h(0.0)
        .padding(8.0)
        .child(
            el().key("picture")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .radius(k.radius.md)
                .clip_rounded(k.radius.md)
                .fill(k.c.bg_deep)
                .child(
                    col()
                        .w_full()
                        .h_full()
                        .items_center()
                        .justify_center()
                        .child(picture),
                ),
        )
        .child(
            col()
                .w_full()
                .px(12.0)
                .pt(16.0)
                .pb(10.0)
                .gap(8.0)
                .child(head)
                .child(style::prose(detail, style::BODY, k.c.text_muted))
                .child(el().h(2.0))
                .child(facts),
        )
        .child(
            el().pin(None, Some(20.0), Some(20.0), None)
                .child(style::radio_mark(k, selected)),
        );
    style::option_card(k, key, title, selected, content)
}

fn two(a: El, b: El) -> El {
    row()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(18.0)
        .items_stretch()
        .role("radiogroup")
        .child(a.enter_delay(0.03).transition(rise()))
        .child(b.enter_delay(0.08).transition(rise()))
}

fn rise() -> Transition {
    Transition::offset(0.0, 18.0).combined(Transition::opacity())
}

fn board_step(s: &AppState, k: &Kit, phone_h: f32) -> El {
    let card = |i: usize, board: Board, tag: El, detail: &str| {
        picture_card(
            k,
            format!("board-{}", board.id()),
            phone(
                k,
                phone_h,
                0.0,
                Screen::About(board.model()),
                Buttons::default(),
                false,
            ),
            board.model(),
            Some(tag),
            detail,
            &[("Identifier", board.identifier()), ("Board", board.id())],
            s.board == board,
        )
        .on_press(move |s: &mut AppState| pick_board(s, i))
    };
    two(
        card(
            0,
            Board::D221,
            style::tag("Tested", Tone::Good),
            "The one this project is developed and tested on.",
        ),
        card(
            1,
            Board::D22,
            style::tag("Less tested", Tone::Warn),
            "Should behave the same, but it has been tried far less.",
        ),
    )
}

fn rom_step(s: &AppState, k: &Kit, phone_h: f32) -> El {
    two(
        picture_card(
            k,
            "rom-lineage".into(),
            phone(k, phone_h, 0.0, Screen::Lineage, Buttons::default(), false),
            "LineageOS",
            Some(style::tag("Recommended", Tone::Good)),
            "Clean, close to stock Android, with little added on top. Start here.",
            &[("Feels like", "Plain Android")],
            s.rom == Rom::Lineage,
        )
        .on_press(|s: &mut AppState| pick_rom(s, 0)),
        picture_card(
            k,
            "rom-evolutionx".into(),
            phone(
                k,
                phone_h,
                0.0,
                Screen::Evolution,
                Buttons::default(),
                false,
            ),
            "Evolution X",
            Some(style::tag("Untested", Tone::Warn)),
            "Pixel looks and many more settings. Not yet tried on an iPhone X.",
            &[("Feels like", "A customisable Pixel")],
            s.rom == Rom::Evolutionx,
        )
        .on_press(|s: &mut AppState| pick_rom(s, 1)),
    )
}

#[allow(clippy::too_many_arguments)]
/// A wide card with an icon, for options that are about words, not looks.
fn row_card(
    k: &Kit,
    key: &str,
    glyph: &'static Icon,
    title: &str,
    tag: Option<El>,
    detail: &str,
    pick_if: Option<&str>,
    selected: bool,
) -> El {
    let tint = if selected {
        k.c.text_accent
    } else {
        k.c.text_muted
    };
    let mut head = row()
        .gap(8.0)
        .center_y()
        .child(text(title).font(style::HEADING).color(k.c.text_base));
    if let Some(tag) = tag {
        head = head.child(tag);
    }
    let mut words = col()
        .grow(1.0)
        .shrink()
        .gap(4.0)
        .child(head)
        .child(style::prose(detail, style::BODY, k.c.text_muted));
    if let Some(why) = pick_if {
        words = words.child(el().h(4.0)).child(
            row()
                .w_full()
                .gap(7.0)
                .child(icon(&icons::ARROW_RIGHT, 14.0).color(k.c.icon_faint))
                .child(
                    style::prose(why, style::SMALL, k.c.text_faint)
                        .grow(1.0)
                        .shrink(),
                ),
        );
    }
    let content = row()
        .w_full()
        .padding(18.0)
        .gap(16.0)
        .items_center()
        .child(
            el().key("tile")
                .size(46.0, 46.0)
                .radius(12.0)
                .center()
                .fill(k.c.bg_deep)
                .border(1.0, k.c.border_muted)
                .child(icon(glyph, 20.0).color(tint)),
        )
        .child(words)
        .child(style::radio_mark(k, selected));
    style::option_card(k, key.into(), title, selected, content)
}

fn root_step(s: &AppState, k: &Kit) -> El {
    let cards = [
        row_card(
            k,
            "root-none",
            &icons::LOCK,
            "No root",
            Some(style::tag("Recommended", Tone::Good)),
            "Android exactly as it was built, with nothing extra to set up or look after.",
            Some("For you if you want to use the phone, not work on it."),
            s.root == RootChoice::None,
        ),
        row_card(
            k,
            "root-kernelsu",
            &icons::FLASK,
            "KernelSU",
            Some(style::tag("Experimental", Tone::Warn)),
            "Root built into the kernel, granted app by app. Not yet confirmed on a real iPhone X.",
            Some("For you if you need root and can recover from a boot that fails."),
            s.root == RootChoice::Kernelsu,
        ),
        row_card(
            k,
            "root-magisk",
            &icons::EXTENSIONS,
            "Magisk",
            Some(style::tag("By hand", Tone::Idle)),
            "Builds without root. You patch the boot image with the Magisk app afterwards.",
            Some("For you if you already know Magisk and want its modules."),
            s.root == RootChoice::Magisk,
        ),
    ];
    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(14.0)
        .role("radiogroup")
        .children(cards.into_iter().enumerate().map(|(i, card)| {
            card.grow(1.0)
                .max_h(210.0)
                .on_press(move |s: &mut AppState| pick_root(s, i))
                .enter_delay(0.03 + i as f32 * 0.05)
                .transition(rise())
        }))
}

fn source_step(s: &AppState, k: &Kit) -> El {
    let build = s.source == BuildSource::Build;
    let card = |i: usize, key, glyph, title, detail, selected| {
        row_card(k, key, glyph, title, None, detail, None, selected)
            .grow(1.0)
            .w(0.0)
            .on_press(move |s: &mut AppState| pick_source(s, i))
    };
    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(14.0)
        .child(
            row()
                .w_full()
                .gap(14.0)
                .items_stretch()
                .role("radiogroup")
                .child(card(
                    0,
                    "source-build",
                    &icons::CODE,
                    "Build it here",
                    "From source, on this computer.",
                    build,
                ))
                .child(card(
                    1,
                    "source-download",
                    &icons::DOWNLOAD,
                    "Download",
                    "A finished release from GitHub.",
                    !build,
                )),
        )
        .child(images_panel(s, k))
}

fn images_panel(s: &AppState, k: &Kit) -> El {
    let (key, e) = match s.source {
        BuildSource::Build => ("images-build", build_tab::screen(s, k)),
        BuildSource::Download => ("images-download", download_tab::screen(s, k)),
    };
    arriving(col().w_full().grow(1.0).min_h(0.0).child(e), key.into())
}

fn guided_view(s: &AppState, k: &Kit, window_h: f32) -> El {
    let step = s.wizard_step;
    let phone_h = (window_h - 420.0).clamp(280.0, 620.0);
    let card_phone_h = (window_h - 460.0).clamp(280.0, 560.0);
    let content = match step {
        WizardStep::Board => board_step(s, k, card_phone_h),
        WizardStep::Rom => rom_step(s, k, card_phone_h),
        WizardStep::Root => root_step(s, k),
        WizardStep::Source => source_step(s, k),
        WizardStep::Flash => install_tab::guided(s, k, Task::Flash, phone_h),
        WizardStep::Boot => install_tab::guided(s, k, Task::Boot, phone_h),
    };

    let subtitle = match step {
        WizardStep::Flash => install_tab::flash_subtitle(s),
        _ => step.subtitle(),
    };

    let mut nav = row().key("wizard-nav").w_full().center_y();
    if step.prev().is_some() {
        nav = nav.child(style::secondary(
            k,
            "wizard-back",
            "Back",
            Some(&icons::ARROW_LEFT),
            |s, _| {
                if let Some(prev) = s.wizard_step.prev() {
                    s.wizard_step = prev;
                }
            },
        ));
    }
    nav = nav.child(el().grow(1.0));
    if let Some(next) = step.next() {
        let go = |s: &mut AppState, _: &mut Tx| {
            if let Some(next) = s.wizard_step.next() {
                s.wizard_step = next;
            }
        };
        // On Flash the card above holds the main action until it's done.
        nav = nav.child(if step == WizardStep::Flash && !s.flash.done {
            style::secondary(k, "wizard-next", "Skip to Boot", None, go)
        } else {
            let label = match next {
                WizardStep::Flash => "Continue to Flash",
                WizardStep::Boot => "Continue to Boot",
                _ => "Continue",
            };
            style::primary(k, "wizard-next", label, Some(&icons::ARROW_RIGHT), true, go)
        });
    }

    let page = col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(20.0)
        .child(
            col()
                .w_full()
                .gap(5.0)
                .child(
                    text(step.title())
                        .font(style::DISPLAY)
                        .color(k.c.text_base)
                        .key("wizard-title"),
                )
                .child(style::prose(subtitle, style::LEAD, k.c.text_muted)),
        )
        .child(content);
    col()
        .key("guided")
        .grow(1.0)
        .shrink()
        .h_full()
        .min_h(0.0)
        .px(30.0)
        .pt(26.0)
        .pb(20.0)
        .gap(18.0)
        .child(arriving(page, format!("wizard-step-{}", step.index())))
        .child(nav)
}

// Advanced.

/// The sidebar, less its padding.
const PICKER_W: f32 = SIDEBAR_W - 32.0;

/// The build target, always in reach.
fn target(s: &AppState, k: &Kit) -> El {
    let field = |name: &str, note: String, control: El| {
        col()
            .w_full()
            .gap(8.0)
            .child(
                row()
                    .w_full()
                    .child(
                        text(name)
                            .font(style::SMALL_STRONG)
                            .color(k.c.text_muted)
                            .grow(1.0),
                    )
                    .child(text(note).font(style::SMALL).color(k.c.text_faint)),
            )
            .child(control.w_full())
    };
    col()
        .key("adv-target")
        .w_full()
        .gap(20.0)
        .child(field(
            "Phone",
            s.board.identifier().into(),
            style::segmented(
                k,
                "board-picker",
                &["d221", "d22"],
                s.board as usize,
                PICKER_W,
                pick_board,
            ),
        ))
        .child(field(
            "System",
            String::new(),
            style::segmented(
                k,
                "rom-picker",
                &["LineageOS", "Evolution X"],
                (s.rom == Rom::Evolutionx) as usize,
                PICKER_W,
                pick_rom,
            ),
        ))
        .child(field(
            "Root",
            match s.root {
                RootChoice::None => String::new(),
                RootChoice::Kernelsu => "experimental".into(),
                RootChoice::Magisk => "patch by hand".into(),
            },
            style::segmented(
                k,
                "root-picker",
                &["None", "KernelSU", "Magisk"],
                s.root as usize,
                PICKER_W,
                pick_root,
            ),
        ))
        .child(field(
            "Images from",
            String::new(),
            style::segmented(
                k,
                "source-picker",
                &["Build", "Download"],
                s.source as usize,
                PICKER_W,
                pick_source,
            ),
        ))
        .child(on_disk(s, k))
}

/// The files a flash needs, and which of them are there.
fn on_disk(s: &AppState, k: &Kit) -> El {
    let have = s.board_images().map(|i| i.have);
    col()
        .key("on-disk")
        .w_full()
        .gap(3.0)
        .child(
            text(format!("In out/{}", s.board.id()))
                .font(style::SMALL_STRONG)
                .color(k.c.text_muted),
        )
        .children(
            Images::names(s.board)
                .into_iter()
                .enumerate()
                .map(|(i, name)| {
                    let here = have.is_some_and(|h| h[i]);
                    let (glyph, tone, ink) = if here {
                        (&icons::CHECK, Tone::Good.color(), k.c.text_muted)
                    } else {
                        (&icons::MINUS, k.c.icon_faint, k.c.text_faint)
                    };
                    row()
                        .h(22.0)
                        .gap(8.0)
                        .center_y()
                        .child(icon(glyph, 14.0).color(tone))
                        .child(text(name).font(style::MONO).color(ink))
                }),
        )
}

/// Advanced has three places to be; the choices live in the sidebar.
fn stage_of(step: WizardStep) -> WizardStep {
    match step {
        WizardStep::Flash | WizardStep::Boot => step,
        _ => WizardStep::Source,
    }
}

const FLOW: &[Beat] = &[
    Beat::new(0.0).opacity(0.25),
    Beat::new(0.6).opacity(1.0),
    Beat::new(1.2).opacity(0.25),
];

fn pipeline(s: &AppState, k: &Kit) -> El {
    let images = match s.stock() {
        _ if s.build.running => (
            Tone::Accent,
            format!(
                "Step {} of {}",
                (build_tab::steps_done(s) + 1).min(build_tab::STEPS.len()),
                build_tab::STEPS.len()
            ),
        ),
        _ if s.download.running => (Tone::Accent, "Downloading".into()),
        _ if s.build.error.is_some() => (Tone::Bad, "Build failed".into()),
        Stock::Ready => (Tone::Good, rom_label(s.rom).into()),
        Stock::Unmarked => (Tone::Good, "Ready".into()),
        Stock::Other(rom) => (Tone::Warn, format!("Only {}", rom_label(rom))),
        Stock::Missing(i) => (
            Tone::Idle,
            format!("{} of {} files", i.present(), i.total()),
        ),
        Stock::Checking => (Tone::Idle, "Checking".into()),
    };
    let task = |task, t: &crate::state::TaskState| match t {
        _ if t.running => (Tone::Accent, install_tab::summary(s, task).2),
        _ if task == Task::Flash && matches!(s.room, Room::Short { .. }) => {
            (Tone::Warn, "Needs space".into())
        }
        _ if t.error.is_some() => (Tone::Bad, "Stopped".into()),
        _ if t.done => (Tone::Good, "Done".into()),
        _ => (Tone::Idle, "Not started".to_owned()),
    };
    let stages = [
        (
            WizardStep::Source,
            &icons::CUBE,
            images,
            s.build.running || s.download.running,
        ),
        (
            WizardStep::Flash,
            &icons::DOWNLOAD,
            task(Task::Flash, &s.flash),
            s.flash.running,
        ),
        (
            WizardStep::Boot,
            &icons::CONSOLE,
            task(Task::Boot, &s.boot),
            s.boot.running,
        ),
    ];
    let here = stage_of(s.advanced_step);
    let mut e = row().key("pipeline").w_full().center_y().role("tablist");
    for (i, (step, glyph, (tone, note), live)) in stages.into_iter().enumerate() {
        if i > 0 {
            let arrow = icon(&icons::CHEVRON_RIGHT, 16.0).color(if live {
                Tone::Accent.color()
            } else {
                k.c.icon_faint
            });
            let arrow = if live {
                arrow.sequence(Sequence::new(FLOW).repeating())
            } else {
                arrow
            };
            e = e.child(el().w(28.0).center().child(arrow));
        }
        let selected = step == here;
        let content = row()
            .grow(1.0)
            .w(0.0)
            .h(68.0)
            .px(14.0)
            .gap(12.0)
            .center_y()
            .child(icon(glyph, 20.0).color(if selected {
                k.c.text_accent
            } else {
                k.c.icon_muted
            }))
            .child(
                col()
                    .grow(1.0)
                    .shrink()
                    .gap(2.0)
                    .child(
                        text(step.rail_label())
                            .font(style::LABEL)
                            .color(k.c.text_base),
                    )
                    .child(
                        row()
                            .gap(7.0)
                            .center_y()
                            .child(style::dot(tone, live))
                            .child(
                                text(note)
                                    .font(style::SMALL)
                                    .color(k.c.text_muted)
                                    .shrink()
                                    .truncate(),
                            ),
                    ),
            );
        e = e.child(
            style::option_card(
                k,
                format!("adv-{}", step.rail_label()),
                step.rail_label(),
                selected,
                content,
            )
            .role("tab")
            .on_press(move |s: &mut AppState| s.advanced_step = step),
        );
    }
    e
}

/// What the selected stage would be on the command line.
fn command(s: &AppState) -> String {
    let board = s.board.id();
    match stage_of(s.advanced_step) {
        WizardStep::Flash => format!("loi install --board {board}"),
        WizardStep::Boot => format!("loi launch --board {board} --usb-console"),
        _ => format!(
            "loi build --board {board} --rom {} --root {}",
            rom_flag(s.rom),
            s.root.build_flag()
        ),
    }
}

fn command_bar(s: &AppState, k: &Kit) -> El {
    let line = command(s);
    style::well(
        k,
        row()
            .key("command")
            .w_full()
            .h(40.0)
            .pl(14.0)
            .pr(8.0)
            .gap(10.0)
            .center_y()
            .child(text("$").font(style::MONO).color(k.c.text_faint))
            .child(
                text(line.clone())
                    .font(style::MONO)
                    .color(k.c.text_base)
                    .grow(1.0)
                    .shrink()
                    .truncate(),
            )
            .child(CopyButton::new(line).label("Copy command").build(k)),
    )
}

fn advanced_view(s: &AppState, k: &Kit) -> El {
    let here = stage_of(s.advanced_step);
    let detail = match here {
        WizardStep::Flash => install_tab::advanced(s, k, Task::Flash),
        WizardStep::Boot => install_tab::advanced(s, k, Task::Boot),
        _ => images_panel(s, k),
    };
    let show_command = here != WizardStep::Source || s.source == BuildSource::Build;
    let mut e = col()
        .key("advanced")
        .grow(1.0)
        .shrink()
        .h_full()
        .min_h(0.0)
        .px(22.0)
        .py(20.0)
        .gap(14.0)
        .child(pipeline(s, k))
        .child(arriving(
            col().w_full().grow(1.0).min_h(0.0).child(detail),
            format!("adv-content-{}", here.index()),
        ));
    if show_command {
        e = e.child(command_bar(s, k));
    }
    e
}

pub fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let k = style::kit();
    let (_, window_h) = cx.window_size();
    let (middle, main) = match s.mode {
        Mode::Beginner => (journey(s, k, window_h), guided_view(s, k, window_h)),
        Mode::Advanced => (target(s, k), advanced_view(s, k)),
    };
    let mut shell = row()
        .key("shell")
        .w_full()
        .h_full()
        .items_stretch()
        .child(sidebar(s, k, middle))
        .child(main);
    // Guided gives the coach the whole stage instead (`install_tab::guided`).
    if s.mode == Mode::Advanced && coaching(s) {
        let phone_h = (window_h - 400.0).clamp(280.0, 460.0);
        shell = shell.child(
            col()
                .key("pane-slot")
                .h_full()
                .min_h(0.0)
                .pt(20.0)
                .pb(20.0)
                .pr(20.0)
                .transition(Transition::offset(40.0, 0.0).combined(Transition::opacity()))
                .child(coach_view::pane(s, k, phone_h)),
        );
    }

    let mut layer = Vec::new();
    install_tab::confirm_dialog(s, k, &mut layer);
    rune_kit::root(style::page(k).child(shell), layer)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coach::Phase;
    use loi_cli::progress::DeviceMode;
    use rune::{Env, Runtime};

    fn start() -> Runtime<AppState> {
        let env = Env {
            system_dark: true,
            scale: 2.0,
        };
        let state = AppState {
            workspace: Some("/nowhere".into()),
            ..AppState::default()
        };
        let mut rt = Runtime::new(state, view, (1240.0, 800.0), env);
        rt.poll = Some(poll);
        rt.frame(0.0);
        rt
    }

    fn press(rt: &mut Runtime<AppState>, key: &str) {
        let (x, y) = rt.find(key).unwrap_or_else(|| panic!("no {key}"));
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        // Let whatever that started finish arriving.
        run(rt, 0.8);
    }

    fn run(rt: &mut Runtime<AppState>, secs: f64) {
        for _ in 0..(secs * 30.0) as usize {
            rt.frame(1.0 / 30.0);
        }
    }

    #[test]
    fn the_switch_moves_between_guided_and_advanced() {
        let mut rt = start();
        assert_eq!(rt.state.mode, Mode::Beginner);
        press(&mut rt, "mode-advanced");
        assert_eq!(rt.state.mode, Mode::Advanced);
        press(&mut rt, "mode-guided");
        assert_eq!(rt.state.mode, Mode::Beginner);
    }

    #[test]
    fn continue_back_and_the_journey_walk_the_steps() {
        let mut rt = start();
        press(&mut rt, "wizard-next");
        press(&mut rt, "wizard-next");
        assert_eq!(rt.state.wizard_step, WizardStep::Root);
        press(&mut rt, "wizard-back");
        assert_eq!(rt.state.wizard_step, WizardStep::Rom);
        press(&mut rt, "journey-Phone");
        assert_eq!(rt.state.wizard_step, WizardStep::Board);
    }

    #[test]
    fn every_guided_choice_lands_in_state() {
        let mut rt = start();
        press(&mut rt, "board-d22");
        assert_eq!(rt.state.board, Board::D22);
        press(&mut rt, "wizard-next");
        press(&mut rt, "rom-evolutionx");
        assert_eq!(rt.state.rom, Rom::Evolutionx);
        press(&mut rt, "wizard-next");
        press(&mut rt, "root-magisk");
        assert_eq!(rt.state.root, RootChoice::Magisk);
        press(&mut rt, "wizard-next");
        press(&mut rt, "source-download");
        assert_eq!(rt.state.source, BuildSource::Download);
    }

    #[test]
    fn the_advanced_sidebar_edits_the_same_choices() {
        let mut rt = start();
        press(&mut rt, "mode-advanced");
        press(&mut rt, "board-picker-1");
        press(&mut rt, "rom-picker-1");
        press(&mut rt, "root-picker-1");
        assert_eq!(
            (rt.state.board, rt.state.rom, rt.state.root),
            (Board::D22, Rom::Evolutionx, RootChoice::Kernelsu)
        );
        assert_eq!(
            command(&rt.state),
            "loi build --board d22 --rom evolutionx --root kernelsu"
        );
        press(&mut rt, "adv-Boot");
        assert_eq!(command(&rt.state), "loi launch --board d22 --usb-console");
    }

    fn flash_ready(rt: &mut Runtime<AppState>, step: WizardStep) {
        rt.update(move |s: &mut AppState, _| {
            s.wizard_step = step;
            s.advanced_step = step;
            s.room = Room::Said;
        });
        run(rt, 1.0);
    }

    #[test]
    fn the_walkthrough_follows_the_phone_untouched() {
        let mut rt = start();
        flash_ready(&mut rt, WizardStep::Flash);
        rt.update(|s: &mut AppState, _| s.device = Some(DeviceMode::Normal));
        run(&mut rt, 13.0);
        assert_eq!(rt.state.coach.phase, Phase::Enter(3));
        // iOS goes down: off the bus, screen black.
        rt.update(|s: &mut AppState, _| s.device = None);
        run(&mut rt, 0.2);
        assert_eq!(rt.state.coach.phase, Phase::Enter(4));
        rt.update(|s: &mut AppState, _| s.device = Some(DeviceMode::Dfu));
        run(&mut rt, 0.2);
        assert_eq!(rt.state.coach.phase, Phase::Ready);
    }

    /// With an iPhone plugged in and everything else ready, the coach is
    /// neither drawn nor running until DFU is what's next.
    #[test]
    fn the_coach_stays_away_until_dfu_is_next() {
        let coach = |rt: &Runtime<AppState>| {
            rt.find("dfu-stage").is_some() || rt.find("phone-pane").is_some()
        };
        for mode in [Mode::Beginner, Mode::Advanced] {
            let mut rt = start();
            rt.update(move |s: &mut AppState, _| {
                s.mode = mode;
                s.device = Some(DeviceMode::Normal);
            });
            for step in WizardStep::ALL {
                rt.update(move |s: &mut AppState, _| {
                    s.wizard_step = step;
                    s.advanced_step = step;
                });
                run(&mut rt, 10.0);
                let boot = step == WizardStep::Boot;
                assert_eq!(coach(&rt), boot, "{mode:?} {step:?}");
                assert_eq!(rt.state.coach.is_timed(), boot, "{mode:?} {step:?}");
                assert!(rt.find("phone-line").is_some());
            }
            // On Flash it takes saying that there is room.
            rt.update(|s: &mut AppState, _| {
                s.wizard_step = WizardStep::Flash;
                s.advanced_step = WizardStep::Flash;
            });
            run(&mut rt, 1.0);
            assert!(!coach(&rt) && rt.find("room-panel").is_some());
            press(&mut rt, "room-made");
            assert!(coach(&rt) && rt.find("room-panel").is_none());
            assert_eq!(rt.state.coach.phase, Phase::Enter(0));
        }
    }

    #[test]
    fn a_failed_space_check_leads_to_resize_apfs_and_back_to_dfu() {
        let mut rt = start();
        flash_ready(&mut rt, WizardStep::Flash);
        rt.update(|s: &mut AppState, _| {
            s.flash.error = Some("insufficient free space".into());
            s.room = Room::Short {
                required: 14 << 30,
                available: 3 << 30,
            };
        });
        run(&mut rt, 1.0);
        assert!(rt.find("dfu-stage").is_none() && rt.find("room-figures").is_some());
        press(&mut rt, "open-resize-apfs");
        assert_eq!(rt.take_url_requests().len(), 1);
        press(&mut rt, "room-made");
        assert!(rt.state.flash.error.is_none() && rt.find("dfu-stage").is_some());
    }

    #[test]
    fn another_phone_has_to_be_asked_about_again() {
        let mut s = AppState {
            room: Room::Said,
            ..AppState::default()
        };
        pick_board(&mut s, 0);
        assert_eq!(s.room, Room::Said);
        pick_board(&mut s, 1);
        assert_eq!(s.room, Room::Unasked);
    }

    #[test]
    fn the_system_can_be_changed_on_the_flash_screen_itself() {
        let mut rt = start();
        for mode in [Mode::Beginner, Mode::Advanced] {
            rt.update(move |s: &mut AppState, _| {
                s.mode = mode;
                s.wizard_step = WizardStep::Flash;
                s.advanced_step = WizardStep::Flash;
                s.rom = Rom::Lineage;
            });
            run(&mut rt, 1.0);
            press(&mut rt, "flash-rom-1");
            assert_eq!(rt.state.rom, Rom::Evolutionx);
            press(&mut rt, "flash-rom-0");
            assert_eq!(rt.state.rom, Rom::Lineage);
        }
    }

    #[test]
    fn flash_asks_before_it_writes() {
        let mut rt = start();
        flash_ready(&mut rt, WizardStep::Flash);
        press(&mut rt, "install-start");
        run(&mut rt, 1.0);
        assert!(!rt.state.flash.running);
        press(&mut rt, "flash-cancel");
        assert!(!rt.state.flash.confirm_open && !rt.state.flash.running);
    }

    /// Nothing may be pushed past the window's edge at the smallest size.
    #[test]
    fn controls_stay_inside_the_smallest_window() {
        let (w, h) = crate::MIN_SIZE;
        let env = Env {
            system_dark: true,
            scale: 1.0,
        };
        let rooms = [
            Room::Unasked,
            Room::Said,
            Room::Short {
                required: 14 << 30,
                available: 3 << 30,
            },
            Room::Taken,
        ];
        let cases = WizardStep::ALL
            .into_iter()
            .flat_map(|step| rooms.map(|room| (step, room)));
        for (step, room) in cases {
            for mode in [Mode::Beginner, Mode::Advanced] {
                let state = AppState {
                    workspace: Some("/nowhere".into()),
                    wizard_step: step,
                    advanced_step: step,
                    mode,
                    room,
                    ..AppState::default()
                };
                let mut rt = Runtime::new(state, view, (w, h), env);
                rt.frame(0.0);
                for key in [
                    "wizard-next",
                    "wizard-back",
                    "mode-toggle",
                    "install-start",
                    "room-made",
                    "open-resize-apfs",
                    "phone-line",
                    "boot-start",
                    "coach-restart",
                    "command",
                ] {
                    if let Some((x, y)) = rt.find(key) {
                        assert!(
                            x > 0.0 && x < w && y > 0.0 && y < h,
                            "{key} at {x},{y} on {mode:?} {step:?} {room:?}"
                        );
                    }
                }
            }
        }
    }
}
