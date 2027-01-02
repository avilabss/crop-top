use crop_top_core::Crop;
use serde::{Deserialize, Serialize};

use crate::glide::Glide;

/// The part of the picture that gets saved, in a frame that always fills the stage, with the rest of the picture
/// around it. The picture moves behind the frame; the frame's corners change the crop itself, and without a shape
/// asked for its edges do too.
///
/// Lengths on the stage are in the screen's own units, those of the crop in pixels of the picture as it's shown.
pub(crate) struct Frame {
    /// The picture's, upright and not turned.
    source: (u32, u32),
    /// Width divided by height.
    shape: f64,
    from: From,
    zoom: f64,
    /// Of the crop, in shares of the picture.
    middle: (f64, f64),
    turns: u8,
    stage: (f64, f64),
    /// What the stage shows: the point of the picture in its middle, and screen units for each pixel.
    view: View,
    pointers: Vec<(u32, (f64, f64))>,
    held: Option<Held>,
    /// How far the picture's and then the crop's x, y, width and height still are from where they belong. As one, or the
    /// two would drift apart.
    glide: Glide<8>,
    /// The same for a turn, in degrees.
    tilt: Glide<1>,
    /// For those who asked their system for less movement: everything is at once where it belongs.
    calm: bool,
    /// Once the stage has a size.
    has_to_land: bool,
}

/// Where the shape comes from.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
enum From {
    Asked,
    Picture,
    Hand,
}

/// What hands made of a frame, to be put back later.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct KeptFrame {
    /// Of the picture it belongs to.
    source: (u32, u32),
    shape: f64,
    from: From,
    zoom: f64,
    middle: (f64, f64),
    turns: u8,
}

#[derive(Clone, Copy)]
struct View {
    x: f64,
    y: f64,
    scale: f64,
}

/// A hand on a corner or an edge. Meanwhile the picture stands still, or it would run away under the finger.
struct Held {
    pointer: u32,
    start: (f64, f64),
    begin: Crop,
    /// Which side it moves: -1 or 1, or 0 for neither.
    side: (i8, i8),
}

/// Where to draw the picture and the frame right now, from the top left of the stage. All in it belongs to one moment.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct FrameView {
    /// The whole picture, turned as [`crate::CropTop::preview`] is.
    pub picture: Rect,
    pub crop: Rect,
    /// The crop in pixels of the picture.
    pub width: u32,
    pub height: u32,
    /// From 1 to [`MOST_ZOOM`].
    pub zoom: f64,
    /// How far the crop is from the left and from the top, in percent of the picture.
    pub left: u32,
    pub top: u32,
    /// The edges can be moved too, not only the corners.
    pub free: bool,
    /// Clockwise in degrees, for the picture and the frame together, around the middle of the crop. Not 0 only for a moment
    /// after a turn.
    pub angle: f64,
    /// A finger or the mouse has hold of it.
    pub held: bool,
    /// It's on its way: ask [`crate::CropTop::glide`] for the next place with every frame the screen shows, until this is
    /// false.
    pub gliding: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// Between the crop and the edge of the stage, so that a finger can get hold of a corner.
pub(crate) const MARGIN: f64 = 24.0;

/// Beyond it a phone's photo gets too coarse.
pub const MOST_ZOOM: f64 = 8.0;

/// How much too large a new picture is, before it settles into its frame.
const LANDING: f64 = 1.0 / 8.0;

/// Screen units by which the frame closes for a moment when something was saved.
const NOD: f64 = 10.0;

/// Screen units for each press of an arrow key. Held keys repeat.
const STEP: f64 = 10.0;

impl Frame {
    /// `shape` is width divided by height, or nothing for the picture's own.
    pub fn new(source: (u32, u32), shape: Option<f64>, stage: (f64, f64), calm: bool) -> Self {
        let mut frame = Self {
            source,
            shape: 1.0,
            from: From::Picture,
            zoom: 1.0,
            middle: (0.5, 0.5),
            turns: 0,
            stage,
            view: View { x: 0.0, y: 0.0, scale: 1.0 },
            pointers: Vec::new(),
            held: None,
            glide: Glide::REST,
            tilt: Glide::REST,
            calm,
            has_to_land: false,
        };
        frame.set_shape(shape);
        frame.glide = Glide::REST;
        frame
    }

    pub fn keep(&self) -> KeptFrame {
        let Self { source, shape, from, zoom, middle, turns, .. } = *self;
        KeptFrame { source, shape, from, zoom, middle, turns }
    }

    /// Not if the picture has another size by now: the crop would show something else, or lie outside of it.
    pub fn put_back(&mut self, kept: KeptFrame) {
        let KeptFrame { source, shape, from, zoom, middle, turns } = kept;
        if source == self.source {
            (self.shape, self.from, self.zoom, self.middle, self.turns) = (shape, from, zoom, middle, turns);
            self.look();
        }
    }

    pub fn set_calm(&mut self, calm: bool) {
        self.calm = calm;
        if calm {
            (self.glide, self.tilt) = (Glide::REST, Glide::REST);
        }
    }

    /// A new picture comes a little too large and settles into its frame.
    pub fn land(&mut self) {
        // Some systems only know the size of the stage once a picture is on it.
        self.has_to_land = self.stage.0.min(self.stage.1) <= 2.0 * MARGIN;
        if self.has_to_land {
            return;
        }
        let [x, y, width, height, crop @ ..] = self.places();
        let (dx, dy) = (width * LANDING, height * LANDING);
        let before = [x - dx / 2.0, y - dy / 2.0, width + dx, height + dy];
        self.come_from([before, crop].concat().try_into().expect("four and four"));
    }

    /// The frame closes a little and opens again, once something was saved.
    pub fn nod(&mut self) {
        if !self.calm {
            self.glide.push([0.0, 0.0, 0.0, 0.0, NOD, NOD, -2.0 * NOD, -2.0 * NOD]);
        }
    }

    /// Everything a little closer to where it belongs. What a hand holds stays, or it would run away under the finger.
    pub fn step(&mut self, seconds: f64) {
        if self.held.is_none() {
            self.glide.step(seconds);
        }
        self.tilt.step(seconds);
    }

    /// Where the picture and the crop belong, one after the other.
    fn places(&self) -> [f64; 8] {
        let (crop, View { x, y, scale }, (w, h)) = (self.crop(), self.view, self.size());
        let (left, top) = (self.stage.0 / 2.0 - x * scale, self.stage.1 / 2.0 - y * scale);
        let (width, height) = (crop.width as f64 * scale, crop.height as f64 * scale);
        [left, top, w * scale, h * scale, left + crop.x as f64 * scale, top + crop.y as f64 * scale, width, height]
    }

    /// Lets everything glide on from places where it was before a change.
    fn come_from(&mut self, before: [f64; 8]) {
        if !self.calm {
            let after = self.places();
            self.glide.add(std::array::from_fn(|i| before[i] - after[i]));
        }
    }

    pub fn set_shape(&mut self, shape: Option<f64>) {
        let before = self.places();
        self.let_go();
        self.from = if shape.is_some() { From::Asked } else { From::Picture };
        let (width, height) = self.size();
        self.shape = shape.unwrap_or(width / height);
        self.zoom = 1.0;
        self.middle = (0.5, 0.5);
        self.look();
        self.come_from(before);
    }

    pub fn set_stage(&mut self, width: f64, height: f64) {
        self.stage = (width, height);
        self.look();
        if self.has_to_land {
            self.land();
        }
    }

    /// Of the picture as it was opened, before any turn.
    pub fn source(&self) -> (u32, u32) {
        self.source
    }

    pub fn turns(&self) -> u8 {
        self.turns
    }

    /// The shape drawn by hand, if it was.
    pub fn drawn(&self) -> Option<f64> {
        (self.from == From::Hand).then_some(self.shape)
    }

    /// A quarter clockwise. What was in the frame stays there; one with a shape asked for keeps that and shows less
    /// or more of it.
    pub fn turn(&mut self) {
        let before = self.places();
        self.let_go();
        self.turns = (self.turns + 1) % 4;
        if self.from != From::Asked {
            self.shape = 1.0 / self.shape;
        }
        self.middle = (1.0 - self.middle.1, self.middle.0);
        self.look();
        if self.calm {
            return;
        }
        // All that was seen, turned as well, and then tilted back by as much: it looks as before and turns from there.
        let turned =
            |[x, y, width, height]: [f64; 4], (cx, cy): (f64, f64)| [cx + cy - y - height, cy - cx + x, height, width];
        let both = |of: [f64; 8], middle: (f64, f64)| -> [f64; 8] {
            let [a, b, c, d, e, f, g, h] = of;
            [turned([a, b, c, d], middle), turned([e, f, g, h], middle)].concat().try_into().expect("four and four")
        };
        let seen: [f64; 8] = std::array::from_fn(|i| before[i] + self.glide.off[i]);
        let middle = (seen[4] + seen[6] / 2.0, seen[5] + seen[7] / 2.0);
        self.glide = Glide { off: [0.0; 8], speed: both(self.glide.speed, (0.0, 0.0)) };
        self.come_from(both(seen, middle));
        self.tilt.add([-90.0]);
    }

    pub fn crop(&self) -> Crop {
        let (w, h) = self.size();
        let exact = w.min(h * self.shape) / self.zoom;
        let width = exact.round().max(1.0);
        // Not from the rounded width, or a side that nobody moved would lose a pixel now and then.
        let height = (exact / self.shape).round().clamp(1.0, h);
        let place =
            |middle: f64, size: f64, all: f64| (middle * all - size / 2.0).clamp(0.0, all - size).round() as u32;
        Crop {
            x: place(self.middle.0, width, w),
            y: place(self.middle.1, height, h),
            width: width as u32,
            height: height as u32,
        }
    }

    pub fn shown(&self) -> FrameView {
        let (crop, (w, h), places) = (self.crop(), self.size(), self.places());
        let [x, y, width, height, left, top, across, down] = std::array::from_fn(|i| places[i] + self.glide.off[i]);
        let is_held = self.held.is_some();
        FrameView {
            picture: Rect { x, y, width, height },
            crop: Rect { x: left, y: top, width: across.max(0.0), height: down.max(0.0) },
            width: crop.width,
            height: crop.height,
            zoom: self.zoom,
            left: (crop.x as f64 / w * 100.0).round() as u32,
            top: (crop.y as f64 / h * 100.0).round() as u32,
            free: self.from != From::Asked,
            angle: self.tilt.off[0],
            held: is_held || !self.pointers.is_empty(),
            gliding: !is_held && self.glide.is_moving() || self.tilt.is_moving(),
        }
    }

    /// By screen units.
    pub fn move_by(&mut self, dx: f64, dy: f64) {
        let (x, y) = (self.stage.0 / 2.0, self.stage.1 / 2.0);
        self.zoom_at((x, y), (x + dx, y + dy), 1.0);
    }

    /// Zooms by a factor, and puts what is at the first point of the stage to the second.
    pub fn zoom_at(&mut self, from: (f64, f64), to: (f64, f64), times: f64) {
        // From where the picture is and not from where the finger wanted it, or it would stick at an edge.
        let (middle, before) = (self.center(), self.fitting(self.crop()));
        self.zoom = (self.zoom * times).clamp(1.0, MOST_ZOOM);
        let after = self.fitting(self.crop());
        let still = |middle: f64, from: f64, to: f64, stage: f64| {
            middle + (from - stage / 2.0) / before - (to - stage / 2.0) / after
        };
        self.put(still(middle.0, from.0, to.0, self.stage.0), still(middle.1, from.1, to.1, self.stage.1));
    }

    /// Around the middle, for a slider or keys.
    pub fn zoom_to(&mut self, zoom: f64) {
        let before = self.places();
        let middle = (self.stage.0 / 2.0, self.stage.1 / 2.0);
        self.zoom_at(middle, middle, zoom / self.zoom);
        self.come_from(before);
    }

    /// The arrow keys: how many steps each way. They move the frame over the picture, or with `resize` the right and the
    /// bottom edge, as a hand on that corner would.
    pub fn nudge(&mut self, x: f64, y: f64, resize: bool) {
        let before = self.places();
        if resize {
            let by = STEP / self.view.scale;
            self.resize(self.crop(), (1, 1), x * by, y * by);
        } else {
            self.move_by(-x * STEP, -y * STEP);
        }
        self.come_from(before);
    }

    /// What a screen reader offers, as nobody holds an action down: -1, 0 or 1 each way, for a tenth of the frame.
    pub fn adjust(&mut self, x: f64, y: f64, resize: bool) {
        let [.., width, height] = self.places();
        self.nudge(x * width / 10.0 / STEP, y * height / 10.0 / STEP, resize);
    }

    /// Which side a hand at this point would move: -1 or 1 across and down, 0 for neither. Nothing if it would move the
    /// picture. `reach` is how far beside a corner or an edge still counts.
    pub fn grip(&self, x: f64, y: f64, reach: f64) -> Option<(i8, i8)> {
        let Rect { x: left, y: top, width, height } = self.shown().crop;
        // The nearer one, for a crop that is smaller than the reach of both.
        let near = |at: f64, start: f64, length: f64| {
            let (first, last) = ((at - start).abs(), (at - start - length).abs());
            if first.min(last) > reach {
                0
            } else if first < last {
                -1
            } else {
                1
            }
        };
        let within = |at: f64, start: f64, length: f64| (start - reach..=start + length + reach).contains(&at);
        if !within(x, left, width) || !within(y, top, height) {
            return None;
        }
        let side = (near(x, left, width), near(y, top, height));
        let is_corner = side.0 != 0 && side.1 != 0;
        (is_corner || side != (0, 0) && self.from != From::Asked).then_some(side)
    }

    /// A finger, or a mouse with its button pressed.
    pub fn press(&mut self, pointer: u32, x: f64, y: f64, reach: f64) {
        if self.held.is_some() {
            return; // a second finger, beside the one on a corner
        }
        if self.pointers.is_empty()
            && let Some(side) = self.grip(x, y, reach)
        {
            // From here on it doesn't glide, so the hand has what it sees.
            self.glide.speed = [0.0; 8];
            self.held = Some(Held { pointer, start: (x, y), begin: self.crop(), side });
            return;
        }
        self.pointers.retain(|(id, _)| *id != pointer);
        self.pointers.push((pointer, (x, y)));
    }

    /// Says whether that moved anything.
    pub fn drag(&mut self, pointer: u32, x: f64, y: f64) -> bool {
        if let Some(held) = &self.held {
            if held.pointer != pointer {
                return false;
            }
            let scale = self.view.scale;
            let (dx, dy) = ((x - held.start.0) / scale, (y - held.start.1) / scale);
            self.resize(held.begin, held.side, dx, dy);
            return true;
        }
        let Some(index) = self.pointers.iter().position(|(id, _)| *id == pointer) else { return false };
        let before = std::mem::replace(&mut self.pointers[index].1, (x, y));
        let other = self.pointers.iter().find(|(id, _)| *id != pointer).map(|(_, at)| *at);
        match other {
            None => self.zoom_at(before, (x, y), 1.0),
            Some(other) => {
                let distance = |at: (f64, f64)| (at.0 - other.0).hypot(at.1 - other.1).max(1.0);
                let between = |at: (f64, f64)| ((at.0 + other.0) / 2.0, (at.1 + other.1) / 2.0);
                self.zoom_at(between(before), between((x, y)), distance((x, y)) / distance(before));
            }
        }
        true
    }

    /// Also when the system takes the finger away.
    pub fn release(&mut self, pointer: u32) {
        self.pointers.retain(|(id, _)| *id != pointer);
        if self.held.as_ref().is_some_and(|held| held.pointer == pointer) {
            let before = self.places();
            self.held = None;
            self.look();
            self.come_from(before);
        }
    }

    /// What a hand on the glass still holds belongs to the crop from before a turn or another shape.
    fn let_go(&mut self) {
        self.pointers.clear();
        self.held = None;
    }

    /// The crop `begin` with some of its sides moved, by pixels of the picture. The others stay.
    fn resize(&mut self, begin: Crop, side: (i8, i8), dx: f64, dy: f64) {
        let (w, h) = self.size();
        let (left, top) = (begin.x as f64, begin.y as f64);
        let (begin_width, begin_height) = (begin.width as f64, begin.height as f64);
        let (x, y) = (side.0 as f64, side.1 as f64);
        let within = |size: f64, least: f64, room: f64| size.max(least).min(room);
        let across = if x < 0.0 { left + begin_width } else { w - left };
        let down = if y < 0.0 { top + begin_height } else { h - top };
        let (mut width, mut height) = (begin_width + x * dx, begin_height + y * dy);
        if self.from == From::Asked {
            // Follows whichever way the hand went further.
            let (wider, higher) = (width / begin_width, height / begin_height);
            let times = if (wider - 1.0).abs() > (higher - 1.0).abs() { wider } else { higher };
            let least = w.min(h * self.shape) / MOST_ZOOM;
            width = within(begin_width * times, least, across.min(down * self.shape));
            height = width / self.shape;
        } else {
            // A side that's shorter already, from zooming in, stays as it is.
            width = within(width, begin_width.min(w / MOST_ZOOM), across);
            height = within(height, begin_height.min(h / MOST_ZOOM), down);
            self.from = From::Hand;
            self.shape = width / height;
        }
        self.zoom = (w.min(h * self.shape) / width).clamp(1.0, MOST_ZOOM);
        let left = if x < 0.0 { left + begin_width - width } else { left };
        let top = if y < 0.0 { top + begin_height - height } else { top };
        self.put(left + width / 2.0, top + height / 2.0);
    }

    /// Of the crop, in pixels and not rounded, or a slow finger would never get past the half of a large one.
    fn center(&self) -> (f64, f64) {
        let (crop, (w, h)) = (self.crop(), self.size());
        let within =
            |middle: f64, size: u32, all: f64| (middle * all).clamp(size as f64 / 2.0, all - size as f64 / 2.0);
        (within(self.middle.0, crop.width, w), within(self.middle.1, crop.height, h))
    }

    fn put(&mut self, x: f64, y: f64) {
        let (w, h) = self.size();
        self.middle = (x / w, y / h);
        self.look();
    }

    fn look(&mut self) {
        if self.held.is_none() {
            let crop = self.crop();
            self.view = View {
                x: crop.x as f64 + crop.width as f64 / 2.0,
                y: crop.y as f64 + crop.height as f64 / 2.0,
                scale: self.fitting(crop),
            };
        }
    }

    /// Screen units for each pixel at which a crop fills the stage.
    fn fitting(&self, crop: Crop) -> f64 {
        let room = |stage: f64| stage - 2.0 * MARGIN;
        // Above nothing, since a stage that isn't shown yet has no size.
        (room(self.stage.0) / crop.width as f64).min(room(self.stage.1) / crop.height as f64).max(1e-6)
    }

    fn size(&self) -> (f64, f64) {
        let (w, h) = (self.source.0 as f64, self.source.1 as f64);
        if self.turns % 2 == 1 { (h, w) } else { (w, h) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_screen_readers_action_is_a_tenth_of_the_frame_on_any_screen() {
        for stage in [(248.0, 198.0), (2048.0, 1548.0)] {
            let mut frame = Frame::new((3000, 2000), None, stage, true);
            frame.adjust(-1.0, 0.0, true);
            assert_eq!((frame.crop().width, frame.crop().height), (2700, 2000));
            frame.adjust(1.0, 0.0, false);
            assert_eq!(frame.crop().x, 270);
        }
    }

    #[test]
    fn lands_as_soon_as_the_stage_has_a_size() {
        let mut known = Frame::new((400, 300), None, (448.0, 348.0), false);
        known.land();
        let mut later = Frame::new((400, 300), None, (0.0, 0.0), false);
        later.land();
        later.set_stage(448.0, 348.0);
        assert!(known.shown().gliding);
        assert_eq!(later.shown(), known.shown());
        for _ in 0..200 {
            later.step(1.0 / 60.0);
        }
        assert!(!later.shown().gliding);
        later.set_stage(500.0, 400.0);
        assert!(!later.shown().gliding, "only once");
    }

    /// A stage on which a pixel of the whole picture is one unit wide.
    fn frame(shape: Option<f64>) -> Frame {
        Frame::new((400, 300), shape, (448.0, 348.0), true)
    }

    fn crop(x: u32, y: u32, width: u32, height: u32) -> Crop {
        Crop { x, y, width, height }
    }

    #[test]
    fn starts_with_the_most_of_the_picture_that_has_the_shape() {
        assert_eq!(frame(None).crop(), crop(0, 0, 400, 300));
        assert_eq!(frame(Some(1.0)).crop(), crop(50, 0, 300, 300));
        assert_eq!(frame(Some(2.0)).crop(), crop(0, 50, 400, 200));
        let shown = frame(None).shown();
        assert_eq!(shown.crop, Rect { x: 24.0, y: 24.0, width: 400.0, height: 300.0 });
        assert_eq!(shown.crop, shown.picture);
    }

    #[test]
    fn a_corner_drawn_by_hand_moves_and_the_opposite_one_stays() {
        let mut frame = frame(None);
        frame.press(1, 24.0, 24.0, 8.0);
        frame.drag(1, 124.0, 74.0);
        assert_eq!(frame.crop(), crop(100, 50, 300, 250));
        // The picture hasn't moved under the finger, and settles once it's gone.
        assert_eq!(frame.shown().picture.x, 24.0);
        frame.release(1);
        assert_eq!(frame.crop(), crop(100, 50, 300, 250));
        assert!((frame.shown().crop.width - 360.0).abs() < 0.001);
        assert_eq!(frame.drawn(), Some(300.0 / 250.0));
    }

    #[test]
    fn an_edge_moves_only_without_a_shape_asked_for() {
        let mut free = frame(None);
        free.press(1, 424.0, 170.0, 8.0);
        free.drag(1, 324.0, 100.0);
        assert_eq!(free.crop(), crop(0, 0, 300, 300));
        let mut fixed = frame(Some(4.0 / 3.0));
        assert_eq!(fixed.grip(424.0, 170.0, 8.0), None);
        assert_eq!(fixed.grip(424.0, 324.0, 8.0), Some((1, 1)));
        fixed.press(1, 424.0, 324.0, 8.0);
        fixed.drag(1, 224.0, 324.0);
        assert_eq!(fixed.crop(), crop(0, 0, 200, 150));
        assert_eq!(fixed.drawn(), None);
    }

    #[test]
    fn the_picture_follows_a_finger_and_stops_at_its_edge() {
        let mut frame = frame(None);
        frame.zoom_to(2.0);
        assert_eq!(frame.crop(), crop(100, 75, 200, 150));
        // Two units for each pixel now.
        frame.press(1, 224.0, 174.0, 8.0);
        frame.drag(1, 264.0, 174.0);
        assert_eq!(frame.crop(), crop(80, 75, 200, 150));
        frame.drag(1, 1000.0, 174.0);
        assert_eq!(frame.crop(), crop(0, 75, 200, 150));
        // And comes back at once.
        frame.drag(1, 980.0, 174.0);
        assert_eq!(frame.crop(), crop(10, 75, 200, 150));
    }

    #[test]
    fn a_slow_finger_gets_there_too() {
        let mut frame = Frame::new((40, 30), None, (448.0, 348.0), true);
        frame.zoom_to(2.0);
        // 20 units for each pixel.
        frame.press(1, 224.0, 174.0, 8.0);
        for step in 1..=100 {
            frame.drag(1, 224.0 + step as f64, 174.0);
        }
        assert_eq!(frame.crop(), crop(5, 8, 20, 15));
    }

    #[test]
    fn zooming_keeps_what_is_under_the_mouse() {
        let mut frame = frame(None);
        frame.zoom_at((124.0, 99.0), (124.0, 99.0), 2.0);
        assert_eq!(frame.crop(), crop(50, 38, 200, 150));
    }

    #[test]
    fn two_fingers_zoom() {
        let mut frame = frame(None);
        frame.press(1, 174.0, 174.0, 8.0);
        frame.press(2, 274.0, 174.0, 8.0);
        frame.drag(1, 124.0, 174.0);
        frame.drag(2, 324.0, 174.0);
        assert!((frame.shown().zoom - 2.0).abs() < 0.001);
        assert_eq!(frame.crop(), crop(100, 75, 200, 150));
    }

    #[test]
    fn turning_keeps_what_is_in_the_frame() {
        let mut frame = frame(None);
        frame.press(1, 24.0, 24.0, 8.0);
        frame.drag(1, 324.0, 224.0);
        frame.release(1);
        assert_eq!(frame.crop(), crop(300, 200, 100, 100));
        frame.turn();
        // The bottom right corner is the bottom left one now.
        assert_eq!(frame.crop(), crop(0, 300, 100, 100));
        for _ in 0..3 {
            frame.turn();
        }
        assert_eq!(frame.crop(), crop(300, 200, 100, 100));
    }

    #[test]
    fn can_be_put_back_as_a_hand_left_it() {
        let mut left = frame(None);
        left.press(1, 24.0, 24.0, 8.0);
        left.drag(1, 124.0, 74.0);
        left.release(1);
        left.turn();
        left.zoom_to(3.0);
        let mut back = frame(None);
        back.put_back(left.keep());
        assert_eq!(back.shown(), left.shown());
        assert_eq!((back.turns(), back.drawn()), (left.turns(), left.drawn()));

        let mut other = Frame::new((300, 400), None, (448.0, 348.0), true);
        other.put_back(left.keep());
        assert_eq!((other.crop(), other.turns()), (crop(0, 0, 300, 400), 0));
    }

    #[test]
    fn a_turn_ends_a_hold() {
        let mut frame = frame(None);
        frame.press(1, 24.0, 24.0, 8.0);
        frame.turn();
        assert!(!frame.drag(1, 200.0, 200.0));
        assert_eq!(frame.crop(), crop(0, 0, 300, 400));
    }

    #[test]
    fn the_keyboard_can_do_the_same() {
        let mut frame = frame(None);
        frame.nudge(-1.0, 0.0, true);
        assert_eq!(frame.crop(), crop(0, 0, 390, 300));
        frame.nudge(1.0, 0.0, false);
        assert_eq!(frame.crop(), crop(10, 0, 390, 300));
    }

    #[test]
    fn stays_within_the_picture_whatever_the_hand_does() {
        for shape in [None, Some(1.0), Some(35.0 / 45.0), Some(16.0 / 9.0)] {
            let mut frame = Frame::new((37, 4001), shape, (300.0, 500.0), true);
            for step in 0..200 {
                // A walk without a pattern that is the same each time.
                let at = |prime: i32| (step * prime % 700 - 100) as f64;
                match step % 7 {
                    0 => frame.press(1, at(31), at(17), 24.0),
                    3 => frame.zoom_to((step % 11) as f64),
                    5 => frame.release(1),
                    6 if step % 5 == 0 => frame.turn(),
                    _ => _ = frame.drag(1, at(13), at(29)),
                }
                let (crop, (w, h)) = (frame.crop(), frame.size());
                assert!(crop.width > 0 && crop.height > 0, "{crop:?}");
                assert!(
                    (crop.x + crop.width) as f64 <= w && (crop.y + crop.height) as f64 <= h,
                    "{crop:?} in {w} × {h}"
                );
            }
        }
    }

    /// The corner of the crop nearest to the top left as people see it, and the picture's.
    fn seen(frame: &Frame) -> [(f64, f64); 2] {
        let FrameView { picture, crop, angle, .. } = frame.shown();
        let (x, y) = (crop.x + crop.width / 2.0, crop.y + crop.height / 2.0);
        let (sin, cos) = angle.to_radians().sin_cos();
        let corners = |rect: Rect| {
            let Rect { x: left, y: top, width, height } = rect;
            [(left, top), (left + width, top), (left, top + height), (left + width, top + height)]
                .map(|(px, py)| (x + (px - x) * cos - (py - y) * sin, y + (px - x) * sin + (py - y) * cos))
                .into_iter()
                .min_by(|a, b| (a.0 + a.1).total_cmp(&(b.0 + b.1)))
                .unwrap()
        };
        [corners(crop), corners(picture)]
    }

    #[test]
    fn nothing_jumps_whatever_is_done_on_the_way() {
        let mut frame = Frame::new((400, 300), None, (448.0, 348.0), false);
        let changes: [&dyn Fn(&mut Frame); 9] = [
            &|frame| frame.set_shape(Some(1.0)),
            &|frame| frame.turn(),
            &|frame| frame.set_shape(Some(9.0 / 16.0)),
            &|frame| frame.zoom_to(3.0),
            &|frame| frame.nudge(1.0, 1.0, false),
            &|frame| frame.turn(),
            &|frame| frame.turn(),
            &|frame| frame.nudge(1.0, 1.0, true),
            &|frame| frame.set_shape(None),
        ];
        for (number, change) in changes.iter().enumerate() {
            for _ in 0..3 {
                frame.step(1.0 / 60.0);
            }
            let before = seen(&frame);
            change(&mut frame);
            for (before, after) in before.into_iter().zip(seen(&frame)) {
                let far = (before.0 - after.0).hypot(before.1 - after.1);
                assert!(far < 0.01, "change {number} jumped by {far}");
            }
            assert!(frame.shown().gliding);
        }
        while frame.shown().gliding {
            frame.step(1.0 / 60.0);
        }
        let shown = frame.shown();
        assert_eq!(shown.angle, 0.0);
        assert!((shown.crop.height - 300.0).abs() < 0.1 && (shown.crop.x - 111.5).abs() < 0.1, "{shown:?}");
    }

    #[test]
    fn a_hand_holds_what_it_sees_in_the_middle_of_a_movement() {
        let mut frame = Frame::new((400, 300), None, (448.0, 348.0), false);
        frame.set_shape(Some(1.0));
        frame.step(0.03);
        let before = frame.shown();
        let corner = (before.crop.x, before.crop.y);
        frame.press(1, corner.0 + 2.0, corner.1 + 2.0, 8.0);
        frame.step(0.03);
        assert_eq!(frame.shown().crop, before.crop);
        frame.drag(1, corner.0 + 42.0, corner.1 + 42.0);
        frame.step(0.03);
        let held = frame.shown();
        assert_eq!(held.picture, before.picture);
        assert!((held.crop.x - corner.0 - 40.0).abs() < 1.0 && held.held && !held.gliding, "{held:?}");
        frame.release(1);
        assert!((frame.shown().crop.x - held.crop.x).abs() < 0.01 && frame.shown().gliding);
    }
}
