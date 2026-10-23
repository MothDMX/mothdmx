//! How a moving head really gets where the DMX sends it. Its motors turn at a limited speed and take a moment to speed
//! up and slow down, so a step with no fade swings the head over (and a short step may move on before it gets there)
//! instead of jumping. The previews (3D stage, the Move card's 3D pad) draw this through `Engine::heads`; the DMX
//! output is unchanged.

/// Top speeds of a typical small LED moving head at its fastest pan/tilt speed, degrees per second.
pub const PAN_SPEED: f32 = 200.0;
pub const TILT_SPEED: f32 = 160.0;
/// How fast the motors speed up and slow down, degrees per second².
pub const ACCEL: f32 = 600.0;

/// One motor: where it points (degrees from the middle) and how fast it turns (degrees per second).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Axis {
    pub pos: f32,
    pub vel: f32,
}

impl Axis {
    pub fn at(pos: f32) -> Self {
        Axis { pos, vel: 0.0 }
    }

    /// Turn towards `target` for `dt` seconds at no more than `max` °/s, speeding up and slowing down at `ACCEL`, and
    /// stop on it.
    pub fn step(&mut self, target: f32, dt: f32, max: f32) {
        self.step_with(target, dt, max, ACCEL);
    }

    /// `step` speeding up and slowing down at `accel` °/s².
    pub fn step_with(&mut self, target: f32, dt: f32, max: f32, accel: f32) {
        let mut left = dt.max(0.0);
        // small steps, so a long frame doesn't overshoot
        while left > 0.0 {
            let h = left.min(0.005);
            left -= h;
            let gap = target - self.pos;
            if gap.abs() < 0.05 && self.vel.abs() < 2.0 {
                *self = Axis::at(target);
                return;
            }
            // the fastest it can go and still stop on the target: v² = 2·a·distance
            let want = gap.signum() * (2.0 * accel * gap.abs()).sqrt().min(max);
            self.vel += (want - self.vel).clamp(-accel * h, accel * h);
            self.pos += self.vel * h;
        }
    }
}

/// A moving head's two motors.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Head {
    pub pan: Axis,
    pub tilt: Axis,
}

impl Head {
    /// Standing still at pan/tilt angles `a`.
    pub fn at(a: (f32, f32)) -> Self {
        Head { pan: Axis::at(a.0), tilt: Axis::at(a.1) }
    }

    pub fn angles(&self) -> (f32, f32) {
        (self.pan.pos, self.tilt.pos)
    }

    /// Turn towards pan/tilt angles `target` for `dt` seconds; `speed` is the share of the top speed (`speed_of`).
    pub fn step(&mut self, target: (f32, f32), dt: f32, speed: f32) {
        self.pan.step(target.0, dt, PAN_SPEED * speed);
        self.tilt.step(target.1, dt, TILT_SPEED * speed);
    }

    /// Still turning.
    pub fn moving(&self) -> bool {
        self.pan.vel != 0.0 || self.tilt.vel != 0.0
    }
}

/// Share of the top speed a pan/tilt speed channel value gives (None: the fixture has none). Most fixtures run fastest
/// at 0 and slowest at 255.
pub fn speed_of(v: Option<u8>) -> f32 {
    v.map(|v| 1.0 - 0.95 * v as f32 / 255.0).unwrap_or(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Run `head` towards `target` in 25 ms frames for `secs`; the pan angle after each frame.
    fn run(head: &mut Head, target: (f32, f32), secs: f32, speed: f32) -> Vec<f32> {
        (0..(secs / 0.025).round() as usize)
            .map(|_| {
                head.step(target, 0.025, speed);
                head.pan.pos
            })
            .collect()
    }

    #[test]
    fn a_jump_in_dmx_is_a_swing_at_motor_speed() {
        let mut h = Head::at((-90.0, 0.0));
        let path = run(&mut h, (90.0, 45.0), 3.0, 1.0);
        // it doesn't jump: after 0.1 s it has barely started; it never goes faster than the motor
        assert!(path[3] < -85.0, "{:?}", &path[..5]);
        assert!(path.windows(2).all(|w| w[1] - w[0] <= PAN_SPEED * 0.025 + 0.01));
        // 180° takes about a second (speeding up, top speed, slowing down), and it stops on the target
        let arrived = path.iter().position(|p| (p - 90.0).abs() < 0.01).unwrap() as f32 * 0.025;
        assert!((1.0..1.4).contains(&arrived), "{arrived}");
        assert!(path.iter().all(|p| *p <= 90.0 + 0.5), "no overshoot to speak of");
        assert_eq!(h.angles(), (90.0, 45.0));
        assert!(!h.moving());
        // a short step moves on before it gets there: it turns back from where it was
        let mut h = Head::at((-90.0, 0.0));
        run(&mut h, (90.0, 0.0), 0.5, 1.0);
        let mid = h.pan.pos;
        assert!(-60.0 < mid && mid < 60.0, "{mid}");
        run(&mut h, (-90.0, 0.0), 3.0, 1.0);
        assert_eq!(h.pan.pos, -90.0);
    }

    #[test]
    fn the_speed_channel_slows_it_down() {
        assert_eq!(speed_of(None), 1.0);
        assert_eq!(speed_of(Some(0)), 1.0);
        assert!((speed_of(Some(255)) - 0.05).abs() < 1e-6);
        let mut fast = Head::at((0.0, 0.0));
        let mut slow = fast;
        run(&mut fast, (90.0, 0.0), 0.5, speed_of(Some(0)));
        run(&mut slow, (90.0, 0.0), 0.5, speed_of(Some(200)));
        assert!(slow.pan.pos < fast.pan.pos / 2.0, "{} {}", slow.pan.pos, fast.pan.pos);
    }
}
