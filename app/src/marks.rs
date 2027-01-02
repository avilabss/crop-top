use crate::frame::{MARGIN, Rect};
use crate::glide::Glide;

/// Shapes that the marks try, as on the website. Nothing is the whole stage.
const TRIES: [Option<f64>; 4] = [None, Some(3.0 / 2.0), Some(1.0), Some(16.0 / 9.0)];

/// Seconds, of which it moves for a sixth.
const EVERY: f64 = 2.4;

/// Seconds. Then it rests, for a window left open.
const FOR: f64 = 60.0;

/// They open up from two thirds of their size, which is enough to be noticed.
const OPENING: f64 = 0.35;

/// With a picture held over them they close by an eighth.
const OVER: f64 = 0.88;

/// Screen units between the marks and what is in the middle. Both are white, and any closer the marks look like a part of the text.
const GAP: f64 = 8.0;

/// Screen units from a corner to the end of a mark, as on the website.
const LONG: f64 = 24.0;

/// The corners of a frame without a picture, on the start screen. They try a few shapes until someone uses the app, and then
/// show the one that's asked for. The only movement that nobody asked for.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct MarksView {
    /// Of the frame, from the top left of the stage.
    pub place: Rect,
    /// Of the marks, along each side from the corner. Less than usual where they would touch what is in the middle, and 0 if there is
    /// no room for them.
    pub long: f64,
    /// Ask again after so many seconds: 0 is with the next frame of the screen. Nothing if they rest until something changes.
    pub wait: Option<f64>,
}

pub(crate) struct Marks {
    /// Where the left, top, right and bottom belong, from the middle of the stage.
    aim: [f64; 4],
    glide: Glide<4>,
    stage: (f64, f64),
    /// For the first time, and not done yet.
    is_opening: bool,
    /// Which of [`TRIES`].
    trying: usize,
    /// Seconds since that one began, and since the first.
    tried: f64,
    played: f64,
    /// Someone uses the app. It doesn't begin again.
    is_over: bool,
}

impl Default for Marks {
    fn default() -> Self {
        Self {
            aim: [0.0; 4],
            glide: Glide::REST,
            stage: (0.0, 0.0),
            is_opening: true,
            trying: 0,
            tried: 0.0,
            played: 0.0,
            is_over: false,
        }
    }
}

/// What the marks go by.
pub(crate) struct Around {
    pub stage: (f64, f64),
    /// The size of what is in the middle.
    pub inside: (f64, f64),
    pub shape: Option<f64>,
    /// A picture is held over it, or the mouse.
    pub is_held: bool,
    pub calm: bool,
}

impl Marks {
    pub fn end(&mut self) {
        self.is_over = true;
    }

    /// `seconds` since the last time. With a stage of another size, a movement that hasn't ended is over: it was made for the old one,
    /// and could turn a small frame inside out. Only the opening begins again, as some systems lay a window out more than once before
    /// anybody sees it.
    pub fn step(&mut self, seconds: f64, around: &Around) -> MarksView {
        self.glide.step(seconds);
        if around.shape.is_some() || around.calm || self.played + seconds > FOR {
            self.end();
        }
        if self.is_over {
            self.trying = 0;
        } else {
            self.played += seconds;
            self.tried += seconds;
            if self.tried >= EVERY {
                self.tried = 0.0;
                let next = (1..=TRIES.len()).map(|by| (self.trying + by) % TRIES.len());
                self.trying = next.into_iter().find(|next| around.fits(around.sides(TRIES[*next]))).unwrap_or(0);
            }
            // The stage has become smaller, or the letters larger
            if !around.fits(around.sides(TRIES[self.trying])) {
                self.trying = 0;
            }
        }
        let (mut width, mut height) = around.sides(around.shape.or(TRIES[self.trying]));
        if around.is_held && around.fits((width * OVER, height * OVER)) {
            (width, height) = (width * OVER, height * OVER);
        }
        let aim = [-width / 2.0, -height / 2.0, width / 2.0, height / 2.0];
        if around.calm {
            self.glide = Glide::REST;
        } else if self.stage != around.stage {
            self.glide = Glide::REST;
            if self.is_opening {
                self.glide.add(aim.map(|far| -far * OPENING));
            }
        } else {
            let mut off = self.aim;
            off.iter_mut().zip(aim).for_each(|(off, aim)| *off -= aim);
            self.glide.add(off);
        }
        (self.aim, self.stage) = (aim, around.stage);
        self.is_opening &= self.glide.is_moving();

        let [left, top, right, bottom] = std::array::from_fn(|i| {
            let middle = if i % 2 == 0 { self.stage.0 } else { self.stage.1 } / 2.0;
            middle + self.aim[i] + self.glide.off[i]
        });
        let wait = if self.glide.is_moving() { Some(0.0) } else { (!self.is_over).then_some(EVERY - self.tried) };
        let place = Rect { x: left, y: top, width: right - left, height: bottom - top };
        MarksView { place, long: around.longest(&place), wait }
    }
}

impl Around {
    /// The largest frame of that shape on the stage.
    fn sides(&self, shape: Option<f64>) -> (f64, f64) {
        let room = |stage: f64| (stage - 2.0 * MARGIN).max(1.0);
        let (width, height) = (room(self.stage.0), room(self.stage.1));
        shape.map_or((width, height), |shape| (width.min(height * shape), height.min(width / shape)))
    }

    /// How long the marks of that frame can be beside what is in the middle.
    fn longest(&self, place: &Rect) -> f64 {
        // From the middle of the stage to the nearer of two sides, and from there to what is in the middle
        let across =
            (self.stage.0 / 2.0 - place.x).min(place.x + place.width - self.stage.0 / 2.0) - self.inside.0 / 2.0 - GAP;
        let down =
            (self.stage.1 / 2.0 - place.y).min(place.y + place.height - self.stage.1 / 2.0) - self.inside.1 / 2.0 - GAP;
        // An upright mark is only in the way if it stands above or below the middle, and a level one if it lies beside it.
        let upright = if across < 0.0 { down } else { LONG };
        let level = if down < 0.0 { across } else { LONG };
        // Shorter than half, they look like dots.
        Some(upright.min(level).min(LONG)).filter(|long| *long >= LONG / 2.0).unwrap_or(0.0)
    }

    fn fits(&self, (width, height): (f64, f64)) -> bool {
        width >= self.inside.0 + 2.0 * GAP && height >= self.inside.1 + 2.0 * GAP
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AROUND: Around =
        Around { stage: (648.0, 448.0), inside: (200.0, 100.0), shape: None, is_held: false, calm: false };

    /// Goes on as a screen would, for that long, and gives back the sizes it came to rest at and for how long it moved.
    fn play(marks: &mut Marks, around: &Around, seconds: f64) -> (Vec<(f64, f64)>, f64) {
        let (mut rests, mut passed, mut moved, mut step) = (Vec::new(), 0.0, 0.0, 0.0);
        while passed < seconds {
            let view = marks.step(step, around);
            step = match view.wait {
                None => break,
                Some(0.0) => 1.0 / 60.0,
                Some(wait) => {
                    rests.push((view.place.width.round(), view.place.height.round()));
                    wait
                }
            };
            moved += if view.wait == Some(0.0) { step } else { 0.0 };
            passed += step;
        }
        (rests, moved)
    }

    #[test]
    fn tries_the_shapes_and_rests_after_a_minute() {
        let mut marks = Marks::default();
        let (rests, moved) = play(&mut marks, &AROUND, 1000.0);
        assert_eq!(rests[..5], [(600.0, 400.0), (600.0, 400.0), (400.0, 400.0), (600.0, 338.0), (600.0, 400.0)]);
        assert_eq!(rests.len(), 26, "one every 2.4 seconds of a minute, and the last one");
        assert!(moved < 12.0, "{moved} seconds, more than a fifth of the minute");
        let rest = marks.step(1.0, &AROUND);
        assert_eq!((rest.place, rest.wait), (Rect { x: 24.0, y: 24.0, width: 600.0, height: 400.0 }, None));
    }

    #[test]
    fn leaves_out_shapes_that_would_cut_into_what_is_in_the_middle() {
        let around = Around { inside: (390.0, 100.0), ..AROUND };
        let (rests, _) = play(&mut Marks::default(), &around, 30.0);
        assert!(rests.len() > 5 && rests.iter().all(|(width, _)| *width == 600.0), "{rests:?}");
    }

    #[test]
    fn gives_up_a_shape_as_soon_as_what_is_in_the_middle_outgrows_it() {
        let mut marks = Marks::default();
        play(&mut marks, &AROUND, 6.0);
        assert_eq!(marks.step(0.0, &AROUND).place.width, 400.0);
        let smaller = Around { stage: (448.0, 348.0), inside: (300.0, 100.0), ..AROUND };
        assert_eq!(marks.step(0.0, &smaller).place, Rect { x: 24.0, y: 24.0, width: 400.0, height: 300.0 });
    }

    #[test]
    fn a_shape_that_is_asked_for_stays() {
        let mut marks = Marks::default();
        play(&mut marks, &AROUND, 5.0);
        let asked = Around { shape: Some(0.5), ..AROUND };
        play(&mut marks, &asked, 5.0);
        let view = marks.step(0.0, &asked);
        assert_eq!((view.place.width, view.place.height, view.wait), (200.0, 400.0, None));
        play(&mut marks, &AROUND, 5.0);
        assert_eq!(marks.step(0.0, &AROUND).wait, None, "it doesn't begin again");
    }

    #[test]
    fn closes_on_a_picture_that_is_held_over_it_and_never_jumps() {
        let mut marks = Marks::default();
        play(&mut marks, &AROUND, 1.0);
        let held = Around { is_held: true, ..AROUND };
        let before = marks.step(0.0, &AROUND).place.width;
        assert_eq!(marks.step(0.0, &held).place.width, before);
        play(&mut marks, &held, 0.5);
        assert_eq!(marks.step(0.0, &held).place.width, 528.0);
    }

    #[test]
    fn another_size_in_the_middle_of_a_movement_never_crosses_the_corners() {
        let large = Around { stage: (564.0, 680.0), ..AROUND };
        // Ten seconds, every twentieth of one: all shapes have been tried by then, also back to the whole stage
        for frames in 0..200 {
            let mut marks = Marks::default();
            for _ in 0..frames * 3 {
                marks.step(1.0 / 60.0, &large);
            }
            let view = marks.step(1.0 / 60.0, &Around { stage: (334.0, 260.0), ..AROUND });
            // The smallest there is: as it opens for the first time
            let (width, height) = (286.0 * (1.0 - OPENING) - 1.0, 212.0 * (1.0 - OPENING) - 1.0);
            assert!(view.place.width > width && view.place.height > height, "after {frames}: {view:?}");
        }
    }

    #[test]
    fn opens_for_the_size_that_it_ends_up_with() {
        let mut marks = Marks::default();
        marks.step(0.0, &Around { stage: (648.0, 548.0), ..AROUND });
        marks.step(0.02, &Around { stage: (648.0, 498.0), ..AROUND });
        let opening = marks.step(0.0, &AROUND).place;
        assert_eq!((opening.width.round(), opening.height.round()), (390.0, 260.0));
        play(&mut marks, &AROUND, 1.0);
        let later = marks.step(0.0, &Around { stage: (848.0, 448.0), ..AROUND });
        assert_eq!(later.place.width, 800.0, "once it is open, a new size is simply there");
    }

    #[test]
    fn marks_get_shorter_beside_what_is_in_the_middle() {
        let long = |stage, inside, shape| {
            let around = Around { stage, inside, shape: Some(shape), is_held: false, calm: true };
            Marks::default().step(0.0, &around).long
        };
        assert_eq!(long((648.0, 448.0), (200.0, 100.0), 1.0), 24.0, "nothing in the way");
        assert_eq!(long((648.0, 448.0), (500.0, 100.0), 1.0), 24.0, "wider than the frame, but far below its corners");
        assert_eq!(long((648.0, 248.0), (400.0, 160.0), 0.8), 12.0, "20 above it, of which 8 stay free");
        assert_eq!(long((648.0, 248.0), (400.0, 162.0), 0.8), 0.0, "too short to be seen as corners");
        assert_eq!(long((648.0, 248.0), (400.0, 200.0), 0.8), 0.0, "no room at all");
        assert_eq!(long((648.0, 248.0), (400.0, 220.0), 2.6), 24.0, "beside it");
    }

    #[test]
    fn stands_still_for_those_who_want_less_movement() {
        let calm = Around { calm: true, ..AROUND };
        let view = Marks::default().step(0.0, &calm);
        assert_eq!((view.place.width, view.wait), (600.0, None));
    }
}
