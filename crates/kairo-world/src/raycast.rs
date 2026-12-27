//! Fast voxel raycast for touch block breaking & placing.

use glam::{IVec3, Vec3};

use crate::world::World;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RayHit {
    pub block: IVec3,
    pub place_pos: IVec3,
}

/// Steps along a ray using small fixed increments (zero allocation, robust across chunk seams).
pub fn raycast_block(world: &World, origin: Vec3, dir: Vec3, max_dist: f32) -> Option<RayHit> {
    let d = dir.normalize_or_zero();
    if d.length_squared() < 1e-6 {
        return None;
    }
    let step = 0.08;
    let mut t = 0.0;
    let mut prev = origin.floor().as_ivec3();
    while t <= max_dist {
        let p = (origin + d * t).floor().as_ivec3();
        if p != prev {
            let b = world.get_block(p.x, p.y, p.z);
            if b.is_solid() {
                return Some(RayHit {
                    block: p,
                    place_pos: prev,
                });
            }
            prev = p;
        }
        t += step;
    }
    None
}
