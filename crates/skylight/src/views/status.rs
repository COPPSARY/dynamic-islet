//! Charger, battery, power mode, Bluetooth devices and what the apps of
//! plugins tell, each with a short animation. The compositor runs all of them.

use super::parts::{color, tinted};
use super::touch::pop;
use super::{left, Activity, Form, Pointer, PILL};
use crate::i18n::{fill, tr, tr_ctx};
use crate::launch::Place;
use crate::render::icons::{self, Icon};
use crate::render::text::{style, Align};
use crate::shape::Shape;
use crate::sources::bluetooth::{Device, Kind};
use crate::sources::alert::Alert;
use crate::sources::github::{self, AlertKind, PrAlert, ReviewState};
use crate::sources::plugins;
use crate::sources::power::{Change, TOGETHER};
use crate::ui::{ms, Layer, Ui};
use std::time::Instant;
use windows::core::{Interface, Result, HSTRING};
use windows::Foundation::Numerics::Vector2;
use windows::UI::Composition::*;

type Rgb = (f32, f32, f32);
const GREEN: Rgb = (0.19, 0.82, 0.35);
const YELLOW: Rgb = (1.0, 0.84, 0.04);
const RED: Rgb = (1.0, 0.27, 0.23);
const BLUE: Rgb = (0.25, 0.61, 1.0);
const PURPLE: Rgb = (0.68, 0.44, 0.98);
const GREY: Rgb = (0.62, 0.62, 0.66);

const WIDE: f32 = 360.0;
const GH_WIDE: f32 = 420.0;
const TALL: f32 = 78.0;
/// The charger only stretches the pill, like on a phone.
const SLIM: (f32, f32) = (300.0, PILL + 4.0);
/// With a second thing on it.
const SLIM_MORE: f32 = 360.0;
/// An alert of an app with more letters than this gets a card.
const SHORT: usize = 34;
/// The bar that shows a level other than the battery's.
const BAR: (f32, f32) = (76.0, 5.0);
const PAD: f32 = 20.0;
const SIGN: f32 = 44.0;
/// Inside of the drawn battery.
const CELL: (f32, f32) = (21.0, 9.0);

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Power(Change),
    Device(Device),
    /// Told by the app of a plugin.
    App(Alert),
    /// GitHub pull request notification.
    GitHub(PrAlert),
}

/// How a message looks.
struct Look {
    title: String,
    note: String,
    icon: &'static Icon,
    tint: Rgb,
    level: Option<u8>,
    bar: Option<u8>,
    slim: bool,
}

fn github_note(alert: &PrAlert) -> String {
    let repo = github::sanitize_text(&alert.repo, 120);
    let title = github::sanitize_text(&alert.title, 160);
    let head = match (!repo.is_empty(), alert.number > 0) {
        (true, true) => format!("{repo} #{}", alert.number),
        (true, false) => repo,
        (false, true) => format!("PR #{}", alert.number),
        (false, false) => String::new(),
    };
    match (!head.is_empty(), !title.is_empty()) {
        (true, true) => format!("{head} \u{b7} {title}"),
        (true, false) => head,
        (false, true) => title,
        (false, false) => tr("Pull request").into(),
    }
}

fn github_look(alert: &PrAlert) -> Look {
    let (title, icon, tint) = match &alert.kind {
        AlertKind::CheckPassed { name, .. } => {
            let name = github::sanitize_text(name, 80);
            let title = if name.is_empty() {
                tr("Check passed").into()
            } else {
                fill(tr("{name} passed"), &[("name", &name.as_str())])
            };
            (title, &icons::CHECK, GREEN)
        }
        AlertKind::CheckFailed { name, .. } => {
            let name = github::sanitize_text(name, 80);
            let title = if name.is_empty() {
                tr("Check failed").into()
            } else {
                fill(tr("{name} failed"), &[("name", &name.as_str())])
            };
            (title, &icons::CROSS, RED)
        }
        AlertKind::ReviewRequested => (tr("Review requested").into(), &icons::BELL, BLUE),
        AlertKind::ReviewRequestRemoved => (tr("Review request removed").into(), &icons::BELL, GREY),
        AlertKind::ReviewSubmitted { reviewer, state } => {
            let (icon, tint, fallback) = match state {
                ReviewState::Approved => (&icons::CHECK, GREEN, tr("Approved")),
                ReviewState::ChangesRequested => (&icons::ALERT, RED, tr("Changes requested")),
                ReviewState::Commented => (&icons::QUOTE, BLUE, tr("Commented")),
                ReviewState::Dismissed => (&icons::QUOTE, GREY, tr("Review dismissed")),
                ReviewState::Pending => (&icons::QUOTE, GREY, tr("Pending review")),
                ReviewState::Unknown(_) => (&icons::QUOTE, BLUE, tr("Reviewed")),
            };
            let title = match reviewer
                .as_deref()
                .map(|s| github::sanitize_text(s, 64))
                .filter(|s| !s.is_empty())
            {
                Some(who) => format!("{who} {}", state.label()),
                None => fallback.into(),
            };
            (title, icon, tint)
        }
        AlertKind::Merged => (tr("PR merged").into(), &icons::GO, PURPLE),
    };
    Look {
        title,
        note: github_note(alert),
        icon,
        tint,
        level: None,
        bar: None,
        slim: false,
    }
}

impl Status {
    fn charger(&self) -> bool {
        matches!(self, Self::Power(Change::Plugged(_) | Change::Unplugged(_)))
    }

    /// What an app did because of the charger.
    fn follows(&self) -> Option<&str> {
        match self {
            Self::App(a) if a.about == "power" => Some(&a.text),
            _ => None,
        }
    }

    fn look(&self) -> Look {
        let look = |title: &str, note: &str, icon, tint| {
            Look { title: title.into(), note: note.into(), icon, tint, level: None, bar: None, slim: false }
        };
        match self {
            Self::Power(Change::Plugged(level)) => {
                let full = *level >= 100;
                Look { level: Some(*level), slim: true, ..look(if full { tr("Charged") } else { tr("Charging") }, "", &icons::BOLT, GREEN) }
            }
            Self::Power(Change::Unplugged(level)) => {
                Look { level: Some(*level), slim: true, ..look(tr("On battery"), "", &icons::BOLT, GREY) }
            }
            Self::Power(Change::Low(level)) => {
                Look { level: Some(*level), ..look(tr("Low battery"), &fill(tr("{level}% left. Plug in soon"), &[("level", &level)]), &icons::BOLT, RED) }
            }
            Self::Power(Change::Saver(true)) => {
                let saving = if cfg!(windows) {
                    tr("On. Windows is saving battery")
                } else if cfg!(target_os = "macos") {
                    tr("On. Your Mac is saving battery")
                } else {
                    tr("On. Saving battery")
                };
                look(tr("Energy saver"), saving, &icons::LEAF, YELLOW)
            },
            Self::Power(Change::Saver(false)) => look(tr("Energy saver"), tr_ctx("Off", "saver"), &icons::LEAF, GREY),
            Self::Power(Change::Mode(name)) => {
                let tint = match *name {
                    "Best efficiency" => GREEN,
                    "Best performance" => RED,
                    _ => BLUE,
                };
                look(tr("Power mode"), tr(name), &icons::GAUGE, tint)
            }
            Self::Device(d) => {
                let icon = match d.kind {
                    Kind::Headphones => &icons::HEADPHONES,
                    Kind::Earbuds => &icons::EARBUDS,
                    Kind::Speaker => &icons::SPEAKER,
                    Kind::Keyboard => &icons::KEYBOARD,
                    Kind::Mouse => &icons::MOUSE,
                    Kind::Gamepad => &icons::GAMEPAD,
                    Kind::Phone => &icons::PHONE,
                    Kind::Watch => &icons::WATCH,
                    Kind::Other => &icons::BLUETOOTH,
                };
                let (note, tint) = if d.on { (tr("Connected"), BLUE) } else { (tr("Disconnected"), GREY) };
                Look { level: d.battery.filter(|_| d.on), ..look(&d.name, note, icon, tint) }
            }
            Self::App(a) => {
                let slim = a.title.chars().count() + a.text.chars().count() <= SHORT;
                let tint = a.tint.map_or(crate::theme::ink(), super::plugin::light);
                Look { bar: a.level.filter(|_| slim), slim, ..look(&a.title, &a.text, super::plugin::glyph(&a.icon), tint) }
            }
            Self::GitHub(alert) => github_look(alert),
        }
    }
}

pub struct StatusView {
    data: Status,
    /// What an app did because of the charger, on the same alert.
    more: String,
    since: Instant,
    card: Layer,
    /// The icon, and the ring that closes around it.
    sign: Layer,
    ring: ShapeVisual,
    circle: CompositionEllipseGeometry,
    pen: CompositionColorBrush,
    /// Charge inside the drawn battery.
    charge: ShapeVisual,
    cell: CompositionRoundedRectangleGeometry,
    fill: CompositionColorBrush,
    bubble: Layer,
    open: bool,
}

impl StatusView {
    pub fn new(ui: &Ui, main: &Shape, data: Status) -> Result<Self> {
        let c = &ui.c;
        let ring = c.CreateShapeVisual()?;
        ring.SetSize(ui.v2((SIGN, SIGN)))?;
        ring.SetCenterPoint(ui.v3((SIGN / 2.0, SIGN / 2.0)))?;
        // Starts at the top instead of the right.
        ring.SetRotationAngleInDegrees(-90.0)?;
        ring.SetOpacity(0.0)?;
        let circle = c.CreateEllipseGeometry()?;
        circle.SetCenter(ui.v2((SIGN / 2.0, SIGN / 2.0)))?;
        circle.SetRadius(ui.v2((SIGN / 2.0 - 1.5, SIGN / 2.0 - 1.5)))?;
        let pen = c.CreateColorBrush()?;
        let line = c.CreateSpriteShapeWithGeometry(&circle)?;
        line.SetStrokeBrush(&pen)?;
        line.SetStrokeThickness(2.4 * ui.scale)?;
        line.SetStrokeStartCap(CompositionStrokeCap::Round)?;
        line.SetStrokeEndCap(CompositionStrokeCap::Round)?;
        ring.Shapes()?.Append(&line)?;

        let charge = c.CreateShapeVisual()?;
        charge.SetSize(ui.v2(CELL))?;
        charge.SetOpacity(0.0)?;
        let cell = c.CreateRoundedRectangleGeometry()?;
        cell.SetCornerRadius(ui.v2((2.4, 2.4)))?;
        let fill = c.CreateColorBrush()?;
        let body = c.CreateSpriteShapeWithGeometry(&cell)?;
        body.SetFillBrush(&fill)?;
        charge.Shapes()?.Append(&body)?;

        let me = Self {
            data,
            more: String::new(),
            since: Instant::now(),
            card: ui.layer((GH_WIDE, TALL), |_| Ok(()))?,
            sign: ui.layer((SIGN, SIGN), |_| Ok(()))?,
            bubble: ui.layer((PILL, PILL), |_| Ok(()))?,
            ring, circle, pen, charge, cell, fill,
            open: false,
        };
        let put = main.content.Children()?;
        put.InsertAtTop(&me.card.visual)?;
        put.InsertAtTop(&me.ring)?;
        put.InsertAtTop(&me.sign.visual)?;
        put.InsertAtTop(&me.charge)?;
        me.draw(ui)?;
        Ok(me)
    }

    pub fn is_github(&self) -> bool {
        matches!(self.data, Status::GitHub(_))
    }

    /// Shows something new. True when it needs an alert of its own, false when
    /// it only adds to what is already open.
    pub fn replace(&mut self, ui: &Ui, data: Status) -> Result<bool> {
        let soon = self.since.elapsed() < TOGETHER;
        self.since = Instant::now();
        // The charger and what an app did about it are one alert, whichever came first.
        if soon && self.data.charger() {
            if let Some(more) = data.follows() {
                self.more = more.into();
                self.draw(ui)?;
                self.place(ui)?;
                return Ok(true);
            }
        }
        if let Some(more) = self.data.follows().filter(|_| soon && data.charger()) {
            self.more = more.into();
            self.data = data;
            self.draw(ui)?;
            if self.open {
                self.place(ui)?;
                self.charge_up(ui, 0)?;
            }
            return Ok(true);
        }
        self.more.clear();
        if let (Status::App(a), Status::App(b)) = (&self.data, &data) {
            // A key held down moves the bar, and does not start over.
            if self.open && (&a.from, &a.about) == (&b.from, &b.about) && self.data.look().slim == data.look().slim {
                self.data = data;
                self.draw(ui)?;
                return Ok(true);
            }
        }
        let late = match (&self.data, &data) {
            (Status::Device(a), Status::Device(b)) => a.name == b.name && a.on == b.on && b.battery.is_some(),
            _ => false,
        };
        if late && !self.open {
            // The battery level came after the card was gone.
            return Ok(false);
        }
        self.data = data;
        self.draw(ui)?;
        if late {
            self.place(ui)?;
            self.charge_up(ui, 0)?;
        } else {
            self.open = false;
        }
        Ok(!late)
    }

    /// Redraws the card in place after the language changes.
    pub fn refresh_text(&self, ui: &Ui) -> Result<()> {
        self.draw(ui)
    }

    fn draw(&self, ui: &Ui) -> Result<()> {
        let look = self.data.look();
        let (w, h) = self.size(Form::Expanded);
        let ink = if look.tint == GREY { 0.75 } else { 1.0 };
        self.card.redraw(ui, |c| {
            // The layer is as large as the largest card, so start at its left.
            let middle = h / 2.0;
            let right = w - PAD;
            let mut room = right;
            if let Some(level) = look.level {
                let (bw, bh) = (CELL.0 + 5.0, CELL.1 + 5.0);
                let x = right - bw - 2.5;
                c.frame((x, middle - bh / 2.0, bw, bh), 4.4, 1.3, &c.white(0.5)?);
                c.pill((x + bw + 1.4, middle - 2.2, 1.7, 4.4), &c.white(0.5)?);
                let area = (x - 60.0, middle - 11.0, 53.0, 22.0);
                let tint = if look.tint == BLUE { crate::theme::ink() } else { look.tint };
                c.text.draw(c.dc, &format!("{level}%"), style(14.5, 620.0, Align::Right), area, &c.color(tint, ink)?)?;
                room = x - 56.0;
            }
            if look.slim {
                tinted(c, look.icon, (PAD + 6.0, middle), 19.0, look.tint, ink)?;
                let area = (PAD + 22.0, middle - 12.0, room - PAD - 22.0, 24.0);
                let name = style(15.0, 620.0, Align::Left);
                c.text.draw(c.dc, &look.title, name, area, &c.white(ink)?)?;
                let note = if self.more.is_empty() { &look.note } else { &self.more };
                if let Some(bar) = look.bar {
                    let (x, y) = (right - BAR.0, middle - BAR.1 / 2.0);
                    c.pill((x, y, BAR.0, BAR.1), &c.white(0.2)?);
                    c.pill((x, y, (BAR.0 * bar as f32 / 100.0).max(BAR.1), BAR.1), &c.white(1.0)?);
                    room = x - 10.0;
                }
                let x = area.0 + c.text.width(&look.title, name)? + 10.0;
                if note.is_empty() || x >= room {
                    return Ok(());
                }
                return c.text.draw(c.dc, note, style(14.0, 500.0, Align::Left), (x, middle - 12.0, room - x, 24.0), &c.white(0.55)?);
            }
            let x = PAD + SIGN + 14.0;
            let plain = look.tint == GREY || look.tint == crate::theme::ink();
            let under = c.color(if plain { crate::theme::ink() } else { look.tint }, if plain { 0.55 } else { 1.0 })?;
            let small = style(13.5, 520.0, Align::Left);
            // Only an app says more than fits on one line.
            let long = c.text.width(&look.note, small)? > room - x;
            let up = if long { 9.0 } else { 0.0 };
            c.text.draw(c.dc, &look.title, style(16.0, 640.0, Align::Left), (x, middle - 21.0 - up, room - x, 23.0), &c.white(1.0)?)?;
            if long {
                return c.text.wrap(c.dc, &look.note, small, (x, middle - 6.0, room - x, 38.0), &under);
            }
            c.text.draw(c.dc, &look.note, small, (x, middle + 1.0, room - x, 20.0), &under)
        })?;
        self.sign.redraw(ui, |c| {
            if look.slim {
                return Ok(());
            }
            c.disc((SIGN / 2.0, SIGN / 2.0), SIGN / 2.0 - 1.0, &c.color(look.tint, 0.18)?);
            tinted(c, look.icon, (SIGN / 2.0, SIGN / 2.0), 25.0, look.tint, ink)
        })
    }

    fn place(&self, ui: &Ui) -> Result<()> {
        let (w, h) = self.size(Form::Expanded);
        let x = left(w);
        self.card.visual.SetOffset(ui.v3((x, 0.0)))?;
        let sign = ui.v3((x + PAD, (h - SIGN) / 2.0));
        self.sign.visual.SetOffset(sign)?;
        self.ring.SetOffset(sign)?;
        self.charge.SetOffset(ui.v3((x + w - PAD - CELL.0 - 5.0, (h - CELL.1) / 2.0)))
    }

    /// Fills the battery up to its level after `wait` milliseconds.
    fn charge_up(&self, ui: &Ui, wait: u64) -> Result<()> {
        let look = self.data.look();
        let Some(level) = look.level else {
            return ui.ease(&self.charge, "Opacity", 0.0, 100);
        };
        let tint = match level {
            0..=20 if look.tint != GREEN => RED,
            _ if look.tint == GREY => crate::theme::ink(),
            _ => GREEN,
        };
        self.fill.SetColor(color(tint, 1.0))?;
        let full = ui.v2((CELL.0 * (level as f32 / 100.0).max(0.12), CELL.1));
        self.charge.StopAnimation(&"Opacity".into())?;
        self.charge.SetOpacity(1.0)?;
        if !ui.motion {
            self.cell.StopAnimation(&"Size".into())?;
            return self.cell.SetSize(full);
        }
        let a = ui.c.CreateVector2KeyFrameAnimation()?;
        a.InsertKeyFrame(0.0, Vector2 { x: 0.0, y: full.y })?;
        a.InsertKeyFrameWithEasingFunction(1.0, full, &soft(ui)?)?;
        a.SetDuration(ms(700))?;
        a.SetDelayTime(ms(wait))?;
        a.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
        self.cell.StartAnimation(&"Size".into(), &a)?;
        if matches!(self.data, Status::Power(Change::Low(_))) {
            // Two slow blinks, enough to be noticed.
            let blink = ui.c.CreateScalarKeyFrameAnimation()?;
            for (at, to) in [(0.0, 1.0), (0.5, 0.25), (1.0, 1.0)] {
                blink.InsertKeyFrame(at, to)?;
            }
            blink.SetDuration(ms(620))?;
            blink.SetDelayTime(ms(wait + 500))?;
            blink.SetIterationCount(2)?;
            self.charge.StartAnimation(&"Opacity".into(), &blink)?;
        }
        Ok(())
    }

    /// Icon first, then the ring closes, then the battery fills.
    fn play(&self, ui: &Ui) -> Result<()> {
        let look = self.data.look();
        self.pen.SetColor(color(look.tint, 1.0))?;
        self.sign.show(ui, !look.slim)?;
        self.charge_up(ui, 240)?;
        // A device that left opens its ring instead.
        let gone = matches!(&self.data, Status::Device(d) if !d.on);
        self.ring.SetOpacity(if look.slim { 0.0 } else { 1.0 })?;
        let (from, to) = if gone { (1.0, 0.0) } else { (0.0, 1.0) };
        if !ui.motion {
            self.circle.StopAnimation(&HSTRING::from("TrimEnd"))?;
            return self.circle.SetTrimEnd(to);
        }
        let a = ui.c.CreateScalarKeyFrameAnimation()?;
        a.InsertKeyFrame(0.0, from)?;
        a.InsertKeyFrameWithEasingFunction(1.0, to, &soft(ui)?)?;
        a.SetDuration(ms(620))?;
        a.SetDelayTime(ms(140))?;
        a.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
        self.circle.StartAnimation(&"TrimEnd".into(), &a)?;
        pop(ui, &self.ring.cast()?, 0.82)
    }
}

/// Quick start and a long, soft end.
fn soft(ui: &Ui) -> Result<CubicBezierEasingFunction> {
    ui.c.CreateCubicBezierEasingFunction(Vector2 { x: 0.22, y: 1.0 }, Vector2 { x: 0.36, y: 1.0 })
}

impl Activity for StatusView {
    fn size(&self, _: Form) -> (f32, f32) {
        if matches!(self.data, Status::GitHub(_)) {
            return (GH_WIDE, TALL);
        }
        match self.data.look().slim {
            true if self.more.is_empty() => SLIM,
            true => (SLIM_MORE, SLIM.1),
            false => (WIDE, TALL),
        }
    }

    fn arrange(&mut self, ui: &Ui, form: Form) -> Result<()> {
        let open = form == Form::Expanded;
        if open && !self.open {
            self.place(ui)?;
            self.play(ui)?;
        } else if !open {
            self.sign.show(ui, false)?;
            ui.ease(&self.ring, "Opacity", 0.0, 140)?;
            ui.ease(&self.charge, "Opacity", 0.0, 140)?;
        }
        self.open = open;
        self.card.show(ui, open)
    }

    /// Never detaches, but every activity has one.
    fn bubble(&self) -> &Layer {
        &self.bubble
    }

    fn pointer(&mut self, _: &Ui, _: Pointer, _: f32, _: f32) -> Result<bool> {
        Ok(false)
    }

    /// Goes to the page of the system settings this is about, or opens the PR.
    fn open(&self) {
        if let Status::GitHub(alert) = &self.data {
            let _ = github::open_pr_url(&alert.url);
            return;
        }
        crate::launch::settings(match &self.data {
            Status::Power(_) => Place::Power,
            Status::Device(_) => Place::Bluetooth,
            Status::App(a) => {
                if let Some(action) = &a.action {
                    plugins::click(&a.from, action);
                }
                return;
            }
            Status::GitHub(_) => return,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use github::CheckOutcome;

    fn sample(kind: AlertKind, repo: &str, number: u64, title: &str) -> PrAlert {
        PrAlert {
            dedupe_key: "k".into(),
            pr_id: "PR_1".into(),
            repo: repo.into(),
            number,
            title: title.into(),
            url: "https://github.com/org/repo/pull/42".into(),
            kind,
        }
    }

    #[test]
    fn github_alert_variants_have_distinct_titles_and_tints() {
        let passed = github_look(&sample(
            AlertKind::CheckPassed { name: "build".into(), outcome: CheckOutcome::Success },
            "org/repo", 42, "Fix bug",
        ));
        assert_eq!(passed.title, "build passed");
        assert_eq!(passed.note, "org/repo #42 \u{b7} Fix bug");
        assert_eq!(passed.tint, GREEN);
        assert!(!passed.slim);

        let failed = github_look(&sample(
            AlertKind::CheckFailed { name: "lint".into(), outcome: CheckOutcome::Failure },
            "org/repo", 42, "Fix bug",
        ));
        assert_eq!(failed.title, "lint failed");
        assert_eq!(failed.tint, RED);

        let req = github_look(&sample(AlertKind::ReviewRequested, "org/repo", 42, "Fix bug"));
        assert_eq!(req.title, "Review requested");
        assert_eq!(req.tint, BLUE);

        let approved = github_look(&sample(
            AlertKind::ReviewSubmitted { reviewer: Some("alice".into()), state: ReviewState::Approved },
            "org/repo", 42, "Fix bug",
        ));
        assert_eq!(approved.title, "alice approved");
        assert_eq!(approved.tint, GREEN);

        let changes = github_look(&sample(
            AlertKind::ReviewSubmitted { reviewer: None, state: ReviewState::ChangesRequested },
            "org/repo", 42, "Fix bug",
        ));
        assert_eq!(changes.title, "Changes requested");
        assert_eq!(changes.tint, RED);

        let merged = github_look(&sample(AlertKind::Merged, "org/repo", 42, "Fix bug"));
        assert_eq!(merged.title, "PR merged");
        assert_eq!(merged.tint, PURPLE);
    }

    #[test]
    fn github_alert_handles_missing_metadata_gracefully() {
        let empty = github_look(&sample(
            AlertKind::CheckFailed { name: "  ".into(), outcome: CheckOutcome::Failure },
            "", 0, "  ",
        ));
        assert_eq!(empty.title, "Check failed");
        assert_eq!(empty.note, "Pull request");

        let only_num = github_look(&sample(AlertKind::Merged, "", 7, ""));
        assert_eq!(only_num.note, "PR #7");

        let only_repo = github_look(&sample(AlertKind::Merged, "org/repo", 0, ""));
        assert_eq!(only_repo.note, "org/repo");

        let only_title = github_look(&sample(AlertKind::Merged, "", 0, "Ship it"));
        assert_eq!(only_title.note, "Ship it");
    }

    #[test]
    fn github_alert_sanitizes_newlines_control_chars_and_bidi() {
        let look = github_look(&sample(
            AlertKind::CheckFailed {
                name: "ci\n\u{0007}\u{202e}job".into(),
                outcome: CheckOutcome::Failure,
            },
            "org/\nrepo\u{202e}",
            42,
            "fix\r\nbug\u{001b}[31m\u{2066}title",
        ));
        assert!(!look.title.contains('\n') && !look.title.contains('\u{0007}') && !look.title.contains('\u{202e}'));
        assert!(look.title.contains('\u{25a1}'));
        assert!(!look.note.contains('\n') && !look.note.contains('\r') && !look.note.contains('\u{001b}') && !look.note.contains('\u{202e}') && !look.note.contains('\u{2066}'));
    }
}
