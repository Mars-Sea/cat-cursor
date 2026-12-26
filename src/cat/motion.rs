//! Pointer travel, steering and foot cadence are distinct. In particular, the
//! velocity created by changing sides must never feed back into steering.
use super::*;

impl Cat {
    pub(super) fn track(&mut self, delta: Vec2, dt: f32) {
        let screen = to_screen(delta, 0.0);
        let travel = screen.length();
        // A nudge after the cat has settled starts at its current stance,
        // rather than sending it back to the direction of the previous chase.
        if self.is_repositioning() && travel > 0.15 && !self.resting() {
            self.way = self.heading;
            self.trail = Vec2::ZERO;
        }
        // A large sample during a sweep is not a teleport. Only dash from
        // rest, and give control back as soon as the pointer keeps moving.
        if travel > 3.5 {
            if travel > 480.0 && self.pace < 120.0 && self.dash == 0.0 && !self.held[0] {
                self.start_dash();
            } else {
                self.dash = 0.0;
            }
        }
        let rate = travel / dt.max(0.0001);
        self.pace = ease(self.pace, rate.min(MAX_SPEED), if rate > self.pace { 22.0 } else { 10.0 }, dt);
        self.pointer_vel = self.pointer_vel.lerp(delta / dt.max(0.0001), 1.0 - (-30.0 * dt).exp());
        // A short stroke in screen space rejects jitter equally along both axes.
        self.trail = (self.trail * (-6.0 * dt).exp() + screen).clamp_length_max(10.0);
        if self.trail.length() > 3.5 {
            self.way = to_ground(self.trail).to_angle();
        }
    }

    pub(super) fn start_dash(&mut self) {
        let distance = to_screen(self.pointer - self.at, 0.0).length();
        if distance > 145.0 {
            self.dash = distance * 6.0;
            self.way = (self.pointer - self.at).to_angle();
        }
    }

    fn steer(&mut self, goal: f32, rate: f32, dt: f32) {
        let mut error = wrap(goal - self.heading);
        // Commit to one arc across the angle discontinuity. Prefer showing
        // the face on a horizontal reversal, even with a noisy Y sample.
        if error.abs() > 2.67 && self.turn_side == 0.0 {
            self.turn_side = if self.heading.cos().abs() > 0.25 { self.heading.cos().signum() } else { error.signum() };
        }
        if error.abs() < 1.1 {
            self.turn_side = 0.0;
        }
        if self.turn_side != 0.0 && error.abs() > 2.15 && error.signum() != self.turn_side {
            error += self.turn_side * TAU;
        }
        let wanted = (error * rate).clamp(-rate, rate);
        self.yaw_rate = ease(self.yaw_rate, wanted, 38.0, dt);
        let step = self.yaw_rate * dt;
        if step * error >= 0.0 && step.abs() >= error.abs() {
            self.heading = wrap(goal);
            self.yaw_rate = 0.0;
        } else {
            self.heading = wrap(self.heading + step);
        }
    }

    pub(super) fn follow(&mut self, dt: f32) {
        // Input can enter a stationary animation on the same tick as a jump.
        if self.stays() || self.dragging {
            self.dash = 0.0;
        }
        let before = self.at;
        let gap = self.pointer - self.at;
        let reach = self.manner.motion.follow_distance;
        let resting = self.resting();
        let side = if self.way.cos() < -0.01 { 1.0 } else { -1.0 };
        let face = FRAC_PI_2 + side * 0.65;
        let stopped = (self.still > 0.46 || self.loading > 0.1) && self.dash == 0.0;
        let calling = self.meow.is_some() && self.pace < 25.0;
        let goal = if matches!(self.act, Some((Act::Stretch, _))) {
            FRAC_PI_2 + side * 1.05
        } else if self.aims() && gap.length() > 4.0 {
            gap.to_angle()
        } else if calling {
            FRAC_PI_2 + side * 0.22
        } else if stopped {
            face
        } else if self.dash > 0.0 && gap.length() > reach {
            gap.to_angle()
        } else {
            self.way
        };
        if !self.stays() || matches!(self.act, Some((Act::Stretch, _))) {
            let rate = if self.aims() || calling {
                19.0
            } else if stopped {
                5.5
            } else {
                // A vertical stroke crosses the same projected body length sooner.
                // At walking pace, pivot promptly, then ease into the last steps.
                let projected = to_screen(dir(goal), 0.0).length();
                let turn = smooth(1.2, 2.2, wrap(goal - self.heading).abs());
                let walking = mix(1.55, 5.8, turn) / projected;
                mix(walking, 17.0, smooth(95.0, 290.0, self.pace))
            };
            self.steer(goal, rate * self.manner.motion.turn_speed, dt);
        } else {
            self.yaw_rate = 0.0;
        }
        if !resting && !self.stays() {
            // Pull only when the cursor has cleared the nose. Inside reach,
            // give the cat time to pivot and step aside instead of backing up.
            let dist = gap.length();
            let pull = (dist - reach).max(0.0);
            if self.dash > 0.0 {
                let speed = self.dash * dist / to_screen(gap, 0.0).length().max(1.0);
                let step = (speed * dt).min(pull * (1.0 - (-44.0 * dt).exp()));
                self.at += gap.normalize_or_zero() * step;
                if pull - step < 4.0 {
                    self.dash = 0.0;
                }
            } else {
                let rate = if self.dragging { 44.0 } else { 32.0 };
                self.at += gap.normalize_or_zero() * pull * (1.0 - (-rate * dt).exp());
                let orbit = stopped || calling || (self.pace < 130.0 && self.yaw_rate.abs() > 0.8 && self.still < 0.05);
                let angle = if orbit { self.heading } else { self.way };
                let mut residual = self.pointer - self.at - dir(angle) * reach;
                // A little clearance for the pointer during a fast horizontal pivot.
                if !orbit && self.way.sin().abs() < 0.25 && self.turn_side != 0.0 {
                    residual.y -= self.heading.sin().max(0.0) * 13.0;
                }
                let limit = if stopped || calling { 225.0 } else { mix(165.0, 28.0, smooth(80.0, 360.0, self.pace)) };
                let shift = residual * (1.0 - (-14.0 * dt).exp());
                self.at += shift.clamp_length_max(limit * dt);
            }
        }
        if !resting && self.dash == 0.0 {
            // Keep normal walking and the pet's chosen stand-off intact.
            // Compress only the extra screen-space lag, smoothly approaching
            // twice the slack. A shake can play in place within a wider area.
            let offset = self.pointer - self.at;
            let distance = offset.length();
            if distance > reach {
                let slack = if self.stays() { 30.0 } else { 8.0 };
                let screen = to_screen(offset, 0.0).length();
                let lag = screen * (1.0 - reach / distance);
                if lag > slack {
                    let excess = lag - slack;
                    let allowed = slack + slack * (excess / lag);
                    self.at += offset * ((lag - allowed) / screen);
                }
            }
        }
        let instant = (self.at - before) / dt.max(0.0001);
        self.vel = self.vel.lerp(instant.clamp_length_max(MAX_SPEED), 1.0 - (-24.0 * dt).exp());
        self.vel_lag.step(self.vel, 300.0, 17.0, dt);
        self.speed = to_screen(self.vel, 0.0).length();
        if self.speed < 0.8 {
            self.speed = 0.0;
        }
        let was_running = self.running;
        if self.speed > 180.0 {
            self.run_hold += dt;
            self.running |= self.run_hold > 0.04;
        } else {
            self.run_hold = 0.0;
            if self.speed < 120.0 {
                self.running = false;
            }
        }
        if was_running != self.running && self.manner.habits.gait == Gait::Step && self.speed > 15.0 {
            self.match_footfalls();
        }
        self.run_blend = ease(self.run_blend, f32::from(self.running), 16.0, dt);
        let alignment = self.vel.normalize_or_zero().dot(dir(self.heading));
        let travel = if alignment < -0.35 {
            -1.0
        } else if alignment.abs() < 0.35 {
            0.0
        } else {
            1.0
        };
        self.stride = (self.stride + travel * dt * self.stride_rate()).rem_euclid(1.0);
        let h = dt / 4.0;
        for _ in 0..4 {
            let acc = (self.yaw_rate.clamp(-8.0, 8.0) - self.yaw_lag) * 210.0 - self.yaw_lag_vel * 13.0;
            self.yaw_lag_vel += acc * h;
            self.yaw_lag += self.yaw_lag_vel * h;
        }
    }

    fn match_footfalls(&mut self) {
        // Preserve the support feet when switching between four-beat and rotary gaits.
        let mut best = f32::INFINITY;
        for i in 0..24 {
            let phase = i as f32 / 24.0;
            let pose = if self.running { pose::gallop(phase, 1.0) } else { pose::walk(phase, 1.3) };
            let error: f32 = pose
                .paws
                .iter()
                .zip(self.pose.paws)
                .map(|(foot, now)| {
                    let d = *foot - now;
                    d.z * d.z + 3.0 * d.y * d.y
                })
                .sum();
            if error < best {
                best = error;
                self.stride = phase;
            }
        }
    }
}
