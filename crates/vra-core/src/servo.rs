//! How the arm of a small hobby servo (SG90) moves. It needs time to turn, it
//! starts and stops gently, and it passes every angle on its way.

/// Full speed in degrees per second. An SG90 at 5 V turns 60° in about 0.15 s.
const TOP_SPEED: f64 = 400.0;
/// How quickly it reaches that speed and brakes again (degrees per second²).
const PICK_UP: f64 = 4000.0;
/// A resting servo ignores changes smaller than this (degrees), so that its
/// arm does not tremble with the last microsecond of the control pulses.
const DEAD_BAND: f64 = 0.7;

/// Where a servo's arm is, in degrees, and how fast it turns.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Arm {
    pub at: f64,
    speed: f64,
    /// The servo has its supply. Without it the arm stays where it is.
    pub powered: bool,
}

impl Default for Arm {
    fn default() -> Self {
        Arm {
            at: 90.0,
            speed: 0.0,
            powered: false,
        }
    }
}

impl Arm {
    /// Turns for `ms` milliseconds towards the angle the program asks for.
    /// `None`: no control pulses, so the servo stops and holds its place.
    pub fn turn(&mut self, to: Option<f64>, ms: f64) {
        let Some(to) = to.filter(|_| self.powered) else {
            self.speed = 0.0;
            return;
        };
        let left = to - self.at;
        if self.speed == 0.0 && left.abs() < DEAD_BAND {
            return;
        }
        let dt = ms / 1000.0;
        // The highest speed from which it can still stop at the right place.
        let brake = (2.0 * PICK_UP * left.abs()).sqrt();
        let wanted = brake.min(TOP_SPEED).copysign(left);
        let most = PICK_UP * dt;
        self.speed += (wanted - self.speed).clamp(-most, most);
        let way = self.speed * dt;
        if way * left >= 0.0 && way.abs() >= left.abs() {
            self.at = to;
            self.speed = 0.0;
        } else {
            self.at += way;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arm(at: f64) -> Arm {
        Arm {
            at,
            powered: true,
            ..Arm::default()
        }
    }

    /// Milliseconds from one angle to another, and the largest step in 10 ms.
    fn swing(from: f64, to: f64) -> (f64, f64) {
        let mut a = arm(from);
        let (mut ms, mut most) = (0.0, 0.0f64);
        while a.at != to && ms < 5000.0 {
            let before = a.at;
            for _ in 0..10 {
                a.turn(Some(to), 1.0);
            }
            most = most.max((a.at - before).abs());
            ms += 10.0;
        }
        (ms, most)
    }

    #[test]
    fn it_takes_as_long_as_a_real_servo() {
        let (quarter, step) = swing(0.0, 90.0);
        assert!((250.0..400.0).contains(&quarter), "{quarter} ms");
        assert!(step < 4.5, "{step} degrees in 10 ms");
        let (half, _) = swing(180.0, 0.0);
        assert!((450.0..650.0).contains(&half), "{half} ms");
    }

    #[test]
    fn it_follows_a_slow_sweep_closely() {
        let mut a = arm(0.0);
        for deg in 0..=180 {
            for _ in 0..15 {
                let before = a.at;
                a.turn(Some(f64::from(deg)), 1.0);
                assert!((a.at - before).abs() < 0.2, "{before} to {}", a.at);
            }
            assert!((a.at - f64::from(deg)).abs() < 1.1, "{} at {deg}", a.at);
        }
    }

    #[test]
    fn it_turns_back_without_a_jump() {
        let mut a = arm(0.0);
        for _ in 0..150 {
            a.turn(Some(180.0), 1.0);
        }
        let (mut before, mut top) = (a.at, a.at);
        for _ in 0..1000 {
            a.turn(Some(0.0), 1.0);
            assert!((a.at - before).abs() <= 0.41);
            top = top.max(a.at);
            before = a.at;
        }
        assert!(top > 40.0 && top < 80.0, "turned at {top}");
        assert_eq!(a.at, 0.0);
    }

    #[test]
    fn it_holds_its_place_without_pulses_or_power() {
        let mut a = arm(90.0);
        for _ in 0..100 {
            a.turn(Some(180.0), 1.0);
        }
        let there = a.at;
        a.turn(None, 1.0);
        assert_eq!(a.at, there);
        a.powered = false;
        for _ in 0..100 {
            a.turn(Some(180.0), 1.0);
        }
        assert_eq!(a.at, there);
    }

    #[test]
    fn it_does_not_tremble() {
        let mut a = arm(90.0);
        for i in 0..100 {
            a.turn(Some(if i % 2 == 0 { 90.4 } else { 89.6 }), 1.0);
        }
        assert_eq!(a.at, 90.0);
    }
}
