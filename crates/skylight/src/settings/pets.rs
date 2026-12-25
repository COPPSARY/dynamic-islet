//! The page of the pets: the one that is pointed at or chosen moves about on top
//! and can get a name, with all of them below.

use super::*;
use crate::views::pet::{Film, Reel};

/// How high a tile is, with the name below it.
pub(super) const ANIMAL: f32 = 90.0;
/// How high the place of the pet on top is, and where it stands in it.
pub(super) const STAGE: f32 = 120.0;
const STANDS: f32 = 28.0;

/// A pet that shows what it is like, in its place on the page.
pub(super) struct Shows {
    place: ContainerVisual,
    reel: Reel,
    now: Option<(Animal, bool)>,
}

impl Settings {
    /// The pet that is pointed at, or else the chosen one, and where its place
    /// begins. None on other pages.
    pub(super) fn presented(&self) -> Option<(Option<Animal>, f32)> {
        self.placed().find_map(|(_, item, r)| {
            let Item::Pets { now, .. } = item else { return None };
            // The one that gets a name stays.
            if let Some((Named::Pet(pet), _)) = &self.rename_edit {
                return Some((Some(*pet), r.start + INSET));
            }
            let over = self.spot().and_then(|at| buttons(item, r.start).into_iter().find(|b| inside(b.0, at)));
            Some((if let Some((_, Pick::Pet(Some(pet)))) = over { Some(pet) } else { *now }, r.start + INSET))
        })
    }

    /// Has that pet move about in its place, or takes it away.
    pub(super) fn present(&mut self, ui: &Ui) -> Result<()> {
        let to = self.presented().and_then(|(pet, y)| Some((pet?, y)));
        let Some((animal, y)) = to else {
            return self.pet.take().map_or(Ok(()), |old| self.sheet.Children()?.Remove(&old.place));
        };
        let dot = dot(ui.scale) * 2.0;
        if self.pet.is_none() {
            let place = ui.c.CreateContainerVisual()?;
            self.sheet.Children()?.InsertAtTop(&place)?;
            let reel = Reel::new(ui, (COLUMNS, ROWS), dot, &place)?;
            self.pet = Some(Shows { place, reel, now: None });
        }
        let Some(shows) = &mut self.pet else { return Ok(()) };
        let high = dot * ROWS as f32 / ui.scale;
        let to = ui.v3((X + INSET + STANDS, y + (STAGE - 14.0 - high) / 2.0));
        shows.place.SetOffset(Vector3 { x: to.x.round(), y: to.y.round(), z: 0.0 })?;
        if shows.now.replace((animal, ui.motion)) != Some((animal, ui.motion)) {
            shows.reel.load(ui, &Film::preview(animal, ui.motion), ui.motion)?;
        }
        Ok(())
    }

    /// The pet that is pointed at or else chosen, and what it is like. It is not
    /// drawn here itself, as it moves.
    pub(super) fn draw_stage(&self, c: &Canvas, now: Option<Animal>, names: &[(Animal, String)], y: f32) -> Result<()> {
        let shown = self.presented().and_then(|p| p.0);
        let stage = (X + INSET, y + INSET, W - INSET * 2.0, STAGE - 14.0);
        let tint = shown.map_or((0.6, 0.6, 0.65), Animal::tint);
        c.card(stage, 14.0, &c.color((0.0, 0.0, 0.0), 0.3)?);
        c.card(stage, 14.0, &c.color(tint, 0.2)?);
        let middle = (stage.0 + STANDS + 40.0, stage.1 + stage.3 / 2.0);
        c.disc(middle, 46.0, &c.color(tint, 0.2)?);
        let (left, wide) = (stage.0 + 146.0, stage.2 - 162.0);
        let (large, small) = (style(19.0, 700.0, Align::Left), style(13.0, 480.0, Align::Left));
        let Some(pet) = shown else {
            tinted(c, &icons::PAW, middle, 44.0, (1.0, 1.0, 1.0), 0.35)?;
            c.text.draw(c.dc, tr("No pet yet"), large, (left, stage.1 + 27.0, wide, 25.0), &c.white(1.0)?)?;
            return c.text.draw(c.dc, tr("Choose one and it moves in at once"), small, (left, stage.1 + 53.0, wide, 19.0), &c.white(0.72)?);
        };
        let (top, name) = (stage.1 + 13.0, nickname(names, pet));
        let typed = self.rename_edit.as_ref().filter(|(what, _)| *what == Named::Pet(pet));
        let (button, says) = naming(y, name);
        let mut about = tr(pet.about());
        if let Some((_, typed)) = typed {
            let field = (left - 10.0, top - 5.0, 250.0, 28.0);
            self.draw_input(c, field, typed, true)?;
            if typed.is_empty() {
                c.text.draw(c.dc, tr(pet.name()), style(14.0, 520.0, Align::Left), (left + 8.0, field.1, 200.0, field.3), &c.white(0.35)?)?;
            }
            about = tr("Enter saves it. Leave it empty for no name");
        } else {
            // What it is stays there, beside a name of its own.
            let room = if now == shown { button.0 - left - 10.0 } else { wide };
            let title = name.unwrap_or(tr(pet.name()));
            c.text.draw(c.dc, title, large, (left, top, room, 25.0), &c.white(1.0)?)?;
            let x = c.text.width(title, large).unwrap_or(0.0) + 9.0;
            if name.is_some() && x + 40.0 < room {
                c.text.draw(c.dc, tr(pet.name()), small, (left + x, top + 3.0, room - x, 20.0), &c.white(0.5)?)?;
            }
            if now == shown {
                let over = self.spot().is_some_and(|at| inside(button, at));
                c.card(button, 8.0, &c.white(if over { 0.24 } else { 0.13 })?);
                c.text.draw(c.dc, tr(says), style(12.5, 580.0, Align::Center), button, &c.white(1.0)?)?;
            }
        }
        c.text.draw(c.dc, about, small, (left, top + 26.0, wide, 19.0), &c.white(0.72)?)?;
        let mut x = left;
        for what in pet.loves() {
            let w = units(tr(what)) * 6.8 + 24.0;
            let area = (x, top + 53.0, w, 25.0);
            c.pill(area, &c.color(tint, 0.3)?);
            c.text.draw(c.dc, tr(what), style(12.0, 580.0, Align::Center), area, &c.white(0.95)?)?;
            x += w + 7.0;
        }
        Ok(())
    }
}

/// The pet on this tile. The first has none.
pub(super) fn pet(tile: usize) -> Option<Animal> {
    Some(Animal::ALL[tile.checked_sub(1)?])
}

pub(super) fn nickname(names: &[(Animal, String)], pet: Animal) -> Option<&str> {
    names.iter().find(|n| n.0 == pet).map(|n| n.1.as_str())
}

/// The button to name the chosen pet, in an item that starts at `y`.
pub(super) fn naming(y: f32, name: Option<&str>) -> (Area, &'static str) {
    let text = if name.is_some() { "Rename" } else { "Give it a name" };
    let w = units(tr(text)) * 6.8 + 24.0;
    ((X + W - INSET * 2.0 - w + 4.0, y + INSET + 12.0, w, 27.0), text)
}

/// Where a tile is, with its name, in an item that starts at `y`.
pub(super) fn pet_tile(y: f32, n: usize) -> Area {
    let x = X + INSET + (n % PETS) as f32 * (PET.0 + 10.0);
    (x, y + INSET + STAGE + (n / PETS) as f32 * (ANIMAL + 10.0), PET.0, ANIMAL)
}

/// `shown` is the one that is pointed at or else chosen.
pub(super) fn draw_pets(ui: &Ui, c: &Canvas, now: Option<Animal>, names: &[(Animal, String)], shown: Option<Animal>, y: f32) -> Result<()> {
    // Half as large again as on the bar, and on whole pixels like there.
    let dot = (3.0 * ui.scale).floor().max(1.0) / ui.scale;
    let whole = |v: f32| (v * ui.scale).round() / ui.scale;
    for n in 0..=Animal::ALL.len() {
        let (pet, (x, top, w, h)) = (pet(n), pet_tile(y, n));
        let (on, over) = (pet == now, pet.is_some() && pet == shown);
        let area = (x, top, w, h - 24.0);
        c.card(area, 12.0, &c.color((0.0, 0.0, 0.0), 0.3)?);
        let tint = pet.map_or((0.6, 0.6, 0.65), Animal::tint);
        c.card(area, 12.0, &c.color(tint, if on || over { 0.3 } else { 0.14 })?);
        if let Some(pet) = pet {
            let corner = (x + (w - dot * COLUMNS as f32) / 2.0, top + (area.3 - dot * ROWS as f32) / 2.0);
            pet.portrait().paint(c, (whole(corner.0), whole(corner.1)), dot)?;
        } else {
            c.pill((x + w / 2.0 - 9.0, top + area.3 / 2.0 - 1.5, 18.0, 3.0), &c.white(0.4)?);
        }
        if on {
            c.frame(area, 12.0, 2.4, &c.color(BLUE, 1.0)?);
        } else {
            c.frame(area, 12.0, 1.0, &c.white(if over { 0.35 } else { 0.08 })?);
        }
        let label = (x - 4.0, top + h - 21.0, w + 8.0, 18.0);
        let style = style(12.5, if on { 640.0 } else { 520.0 }, Align::Center);
        let name = pet.map_or(tr("None"), |p| nickname(names, p).unwrap_or(tr(p.name())));
        c.text.draw(c.dc, name, style, label, &c.white(if on || over { 1.0 } else { 0.7 })?)?;
    }
    Ok(())
}
