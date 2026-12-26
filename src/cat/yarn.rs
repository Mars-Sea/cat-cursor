//! A small toy kept inside the existing click-through overlay. Positions are
//! relative to the cat, velocities refer to the desk so a throw can roll free.
use super::*;

#[derive(Clone, Copy, Debug, Default)]
pub struct Yarn {
    pub ground: Vec2,
    pub height: f32,
    pub angle: f32,
    pub opacity: f32,
    velocity: Vec2,
    rise: f32,
    held: bool,
    age: f32,
}

impl Cat {
    pub(super) fn play_yarn(&mut self, dt: f32, travel: Vec2) {
        if self.feedback().prop == crate::pet::Prop::Off || !self.yarn_enabled || self.ball > 0.1 || self.dizzy > 0.1 {
            self.yarn = None;
            return;
        }
        if self.dragging {
            let paws = (self.pose.paws[0] + self.pose.paws[1]) * 0.5;
            let height = self.manner.grip.map_or(10. + paws.y.max(0.) * 0.55, |pt| (-pt.y - 9.).max(0.));
            let grip = self
                .manner
                .grip
                .map_or_else(|| to_screen(self.world_ground(paws) - self.at, 0.), |pt| pt + vec2(0., height + 9.));
            let native = self.native(Trigger::Drag);
            let yarn = self.yarn.get_or_insert(Yarn { ground: grip, ..Default::default() });
            let step = (grip - yarn.ground) * (1.0 - (-32.0 * dt).exp());
            yarn.ground += step;
            yarn.height = height;
            yarn.velocity = self.pointer_vel.clamp_length_max(180.0);
            yarn.angle += (travel.x + step.x) / 9.0;
            yarn.opacity = if native { self.stretch } else { (yarn.opacity + dt * 12.).min(1.) };
            yarn.held = true;
            yarn.age = 0.0;
        } else if let Some(yarn) = self.yarn.as_mut() {
            if yarn.held {
                yarn.held = false;
                yarn.rise = 58.0;
                yarn.velocity = to_screen(yarn.velocity, 0.0);
            }
            yarn.age += dt;
            yarn.rise -= 520.0 * dt;
            yarn.height += yarn.rise * dt;
            if yarn.height < 0.0 {
                yarn.height = 0.0;
                yarn.rise = -yarn.rise * 0.38;
                yarn.velocity *= 0.84;
            }
            yarn.ground += yarn.velocity * dt - travel;
            yarn.angle += yarn.velocity.x * dt / 9.0;
            yarn.velocity *= (-2.5 * dt).exp();
            yarn.opacity = yarn.opacity.min(1.0 - smooth(0.5, 0.85, yarn.age));
            let offset = yarn.ground;
            if yarn.age >= 0.85 || offset.x.abs() > 78.0 || !(-88.0..44.).contains(&offset.y) {
                self.yarn = None;
            }
        }
    }
}
