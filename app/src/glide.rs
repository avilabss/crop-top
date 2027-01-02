/// How quickly things get there, per second. They've done 95 % of the way after 0.28 s, as on the website.
const RATE: f64 = 17.0;

/// Seconds, two frames of a slow screen. After a pause it goes on from where it was seen last.
const LONGEST_STEP: f64 = 0.034;

/// In screen units or degrees, and those per second: less than this nobody sees.
const FAR: f64 = 0.1;
const FAST: f64 = 5.0;

/// Numbers on their way to where they belong. Kept is only how far off each still is, and that shrinks as on a spring that
/// just doesn't swing. So something new can be asked for at any moment without a jump: the difference is added here.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Glide<const N: usize> {
    pub off: [f64; N],
    pub speed: [f64; N],
}

impl<const N: usize> Glide<N> {
    pub const REST: Self = Self { off: [0.0; N], speed: [0.0; N] };

    pub fn add(&mut self, by: [f64; N]) {
        for (off, by) in self.off.iter_mut().zip(by) {
            *off += by;
        }
    }

    /// Sends everything out by this much at the most, and lets it come back.
    pub fn push(&mut self, by: [f64; N]) {
        for (speed, by) in self.speed.iter_mut().zip(by) {
            // Such a spring, pushed at a speed v, gets as far as v / (rate × e).
            *speed += by * RATE * std::f64::consts::E;
        }
    }

    pub fn is_moving(&self) -> bool {
        self.off.iter().any(|off| off.abs() > FAR) || self.speed.iter().any(|speed| speed.abs() > FAST)
    }

    pub fn step(&mut self, seconds: f64) {
        let time = seconds.clamp(0.0, LONGEST_STEP);
        let left = (-RATE * time).exp();
        for (off, speed) in self.off.iter_mut().zip(&mut self.speed) {
            let pull = *speed + RATE * *off;
            *off = (*off + pull * time) * left;
            *speed = (*speed - RATE * pull * time) * left;
        }
        if !self.is_moving() {
            *self = Self::REST;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gets_there_without_swinging_past() {
        let mut glide = Glide { off: [100.0], ..Glide::REST };
        let mut before = 100.0;
        for _ in 0..17 {
            glide.step(1.0 / 60.0);
            assert!((0.0..before).contains(&glide.off[0]), "{glide:?}");
            before = glide.off[0];
        }
        assert!(before < 5.0, "{before}");
        for _ in 0..30 {
            glide.step(1.0 / 60.0);
        }
        assert_eq!(glide, Glide::REST);
    }

    #[test]
    fn a_push_goes_as_far_as_said_and_comes_back() {
        let mut glide = Glide::REST;
        glide.push([10.0]);
        let mut furthest = 0.0_f64;
        while glide.is_moving() {
            glide.step(1.0 / 120.0);
            furthest = furthest.max(glide.off[0]);
        }
        assert!((9.8..=10.0).contains(&furthest), "{furthest}");
    }
}
