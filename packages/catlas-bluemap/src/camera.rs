use crate::math::{Mat4, Ray, Vec3};
use catlas_map::{Camera as Camera2D, Point};

pub const MIN_PITCH: f64 = 0.22; // ~12.6 deg
pub const MAX_PITCH: f64 = 1.54; // ~88.2 deg (avoids gimbal singularity)
pub const DEFAULT_PITCH: f64 = 0.78; // ~45 deg
pub const MIN_DISTANCE: f64 = 8.0;
pub const MAX_DISTANCE: f64 = 8_000.0;
pub const DEFAULT_FOV_Y: f64 = 50.0_f64 * std::f64::consts::PI / 180.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlueMapProjection {
    Perspective,
    /// North-up top view. Keep the perspective angles for switching back.
    Orthographic,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlueMapCamera {
    pub projection: BlueMapProjection,
    /// Ground/world point the camera orbits around.
    pub target: Vec3,
    /// Azimuth in radians (`0` = north is up on screen, camera is to the south `+Z`).
    pub yaw: f64,
    /// Elevation angle in radians above the horizontal plane.
    pub pitch: f64,
    /// Distance from `target` to the eye in Minecraft blocks.
    pub distance: f64,
    /// Vertical field of view in radians.
    pub fov_y: f64,
    /// Logical viewport dimensions `(width, height)`.
    pub size: (f64, f64),
}

impl Default for BlueMapCamera {
    fn default() -> Self {
        Self {
            target: Vec3::new(0.0, 64.0, 0.0),
            yaw: 0.0,
            pitch: DEFAULT_PITCH,
            distance: 160.0,
            projection: BlueMapProjection::Perspective,
            fov_y: DEFAULT_FOV_Y,
            size: (1280.0, 720.0),
        }
    }
}

impl BlueMapCamera {
    pub fn eye(&self) -> Vec3 {
        if self.projection == BlueMapProjection::Orthographic {
            return self.target + Vec3::UP * self.distance;
        }
        let cos_p = self.pitch.cos();
        let offset = Vec3::new(
            self.yaw.sin() * cos_p,
            self.pitch.sin(),
            self.yaw.cos() * cos_p,
        ) * self.distance;
        self.target + offset
    }

    pub fn near_far(&self) -> (f64, f64) {
        let near = (self.distance * 0.01).clamp(0.5, 50.0);
        let far = (self.distance * 25.0).clamp(1_500.0, 40_000.0);
        match self.projection {
            BlueMapProjection::Perspective => (near, far),
            // Tall buildings can extend above the nominal eye at close zoom.
            BlueMapProjection::Orthographic => (-far, far),
        }
    }

    pub fn aspect(&self) -> f64 {
        if self.size.1 <= 0.0 {
            1.0
        } else {
            (self.size.0 / self.size.1).max(0.05)
        }
    }

    pub fn view_matrix(&self) -> Mat4 {
        let up = match self.projection {
            BlueMapProjection::Perspective => Vec3::UP,
            BlueMapProjection::Orthographic => Vec3::new(0.0, 0.0, -1.0),
        };
        Mat4::look_at(self.eye(), self.target, up)
    }

    pub fn projection_matrix(&self) -> Mat4 {
        let (near, far) = self.near_far();
        match self.projection {
            BlueMapProjection::Perspective => {
                Mat4::perspective(self.fov_y, self.aspect(), near, far)
            }
            BlueMapProjection::Orthographic => {
                // Match the perspective scale at the target.
                let half_height = self.distance * (self.fov_y * 0.5).tan();
                Mat4::orthographic(half_height * self.aspect(), half_height, near, far)
            }
        }
    }

    pub fn view_projection_matrix(&self) -> Mat4 {
        self.projection_matrix().multiply(self.view_matrix())
    }

    /// Projects a world point to `(screen_x, screen_y, ndc_z)`.
    /// Returns `None` if behind the camera or outside the clip depth range.
    pub fn project(&self, world: Vec3) -> Option<(f64, f64, f64)> {
        if self.size.0 <= 0.0 || self.size.1 <= 0.0 {
            return None;
        }
        let vp = self.view_projection_matrix();
        let clip = vp.mul_vec4([world.x, world.y, world.z, 1.0]);
        if clip[3] <= 1e-6 {
            return None;
        }
        let inv_w = 1.0 / clip[3];
        let ndc_x = clip[0] * inv_w;
        let ndc_y = clip[1] * inv_w;
        let ndc_z = clip[2] * inv_w;
        if !(-1.0..=1.0).contains(&ndc_z) {
            return None;
        }
        let sx = (ndc_x * 0.5 + 0.5) * self.size.0;
        let sy = (0.5 - ndc_y * 0.5) * self.size.1;
        Some((sx, sy, ndc_z))
    }

    /// Unprojects logical screen coordinates `(sx, sy)` into a world-space ray.
    pub fn screen_ray(&self, sx: f64, sy: f64) -> Option<Ray> {
        if self.size.0 <= 0.0 || self.size.1 <= 0.0 {
            return None;
        }
        let inv_vp = self.view_projection_matrix().invert()?;
        let ndc_x = (sx / self.size.0) * 2.0 - 1.0;
        let ndc_y = 1.0 - (sy / self.size.1) * 2.0;
        let near = inv_vp.mul_vec4([ndc_x, ndc_y, -1.0, 1.0]);
        let far = inv_vp.mul_vec4([ndc_x, ndc_y, 1.0, 1.0]);
        if near[3].abs() < 1e-9 || far[3].abs() < 1e-9 {
            return None;
        }
        let p0 = Vec3::new(near[0] / near[3], near[1] / near[3], near[2] / near[3]);
        let p1 = Vec3::new(far[0] / far[3], far[1] / far[3], far[2] / far[3]);
        Some(Ray {
            origin: p0,
            dir: (p1 - p0).normalize(),
        })
    }

    /// Intersects the screen ray with the horizontal plane at `Y = self.target.y`.
    pub fn ground_point(&self, sx: f64, sy: f64) -> Option<Vec3> {
        let ray = self.screen_ray(sx, sy)?;
        ray.intersect_y_plane(self.target.y)
    }

    /// Pans the camera so the world point at `from` moves to `to` on the target plane.
    pub fn pan_screen(&mut self, from: (f64, f64), to: (f64, f64)) {
        if let (Some(a), Some(b)) = (
            self.ground_point(from.0, from.1),
            self.ground_point(to.0, to.1),
        ) {
            let delta = a - b;
            let max_step = self.distance * 2.0;
            if self.projection == BlueMapProjection::Orthographic
                || delta.x.hypot(delta.z) <= max_step
            {
                self.target.x += delta.x;
                self.target.z += delta.z;
                return;
            }
        }
        // Fallback when dragging near the horizon.
        let dx = to.0 - from.0;
        let dy = to.1 - from.1;
        let blocks_per_px = (2.0 * self.distance * (self.fov_y * 0.5).tan()) / self.size.1.max(1.0);
        let right = Vec3::new(self.yaw.cos(), 0.0, -self.yaw.sin());
        let forward = Vec3::new(-self.yaw.sin(), 0.0, -self.yaw.cos());
        let shift = right * (-dx * blocks_per_px) + forward * (dy * blocks_per_px);
        self.target.x += shift.x;
        self.target.z += shift.z;
    }

    /// Orbits the camera by screen pixel delta `(dx, dy)`.
    pub fn orbit(&mut self, dx: f64, dy: f64) {
        if self.projection == BlueMapProjection::Orthographic {
            return;
        }
        self.yaw -= dx * 0.006;
        self.pitch = (self.pitch + dy * 0.006).clamp(MIN_PITCH, MAX_PITCH);
    }

    /// Resets camera orientation to north-up with the default oblique tilt.
    pub fn reset_orientation(&mut self) {
        self.yaw = 0.0;
        self.pitch = DEFAULT_PITCH;
    }

    /// Zooms by multiplying `distance` by `factor` while keeping `(sx, sy)` anchored.
    pub fn zoom_at(&mut self, sx: f64, sy: f64, factor: f64) {
        let before = self.ground_point(sx, sy);
        self.distance = (self.distance * factor).clamp(MIN_DISTANCE, MAX_DISTANCE);
        if let (Some(before), Some(after)) = (before, self.ground_point(sx, sy)) {
            let delta = before - after;
            let max_shift = self.distance * 2.0;
            if self.projection == BlueMapProjection::Orthographic
                || delta.x.hypot(delta.z) <= max_shift
            {
                self.target.x += delta.x;
                self.target.z += delta.z;
            }
        }
    }

    /// Syncs from a 2D Catlas map camera while preserving `yaw`, `pitch`, and `terrain_y`.
    pub fn from_2d(cam: Camera2D, terrain_y: f64, yaw: f64, pitch: f64) -> Self {
        let h = if cam.size.y > 0.0 { cam.size.y } else { 720.0 };
        let w = if cam.size.x > 0.0 { cam.size.x } else { 1280.0 };
        let visible_blocks_y = h / cam.scale().max(1e-6);
        let distance = (visible_blocks_y / (2.0 * (DEFAULT_FOV_Y * 0.5).tan()))
            .clamp(MIN_DISTANCE, MAX_DISTANCE);
        Self {
            target: Vec3::new(cam.center.x, terrain_y, cam.center.y),
            yaw,
            pitch: pitch.clamp(MIN_PITCH, MAX_PITCH),
            distance,
            projection: BlueMapProjection::Perspective,
            fov_y: DEFAULT_FOV_Y,
            size: (w, h),
        }
    }

    /// Converts the 3D camera back to an equivalent 2D map center and zoom level.
    pub fn to_2d_center_and_zoom(&self, reference_zoom: f64) -> (Point, f64) {
        let h = if self.size.1 > 0.0 {
            self.size.1
        } else {
            720.0
        };
        let visible_blocks_y = (2.0 * self.distance * (self.fov_y * 0.5).tan()).max(1e-3);
        let scale = h / visible_blocks_y;
        let zoom = reference_zoom + scale.log2();
        (Point::new(self.target.x, self.target.z), zoom)
    }

    /// Returns a bounded `[min_x, min_z, max_x, max_z]` bounding box around the visible frustum
    /// suitable for Catlas `/viewport` queries.
    pub fn visible_xz_bbox(&self) -> [f64; 4] {
        let max_radius = (self.distance * 3.0).clamp(128.0, 2048.0);
        let mut min_x = self.target.x - self.distance * 0.6;
        let mut max_x = self.target.x + self.distance * 0.6;
        let mut min_z = self.target.z - self.distance * 0.6;
        let mut max_z = self.target.z + self.distance * 0.6;
        for (sx, sy) in [
            (0.0, 0.0),
            (self.size.0, 0.0),
            (0.0, self.size.1),
            (self.size.0, self.size.1),
        ] {
            if let Some(p) = self.ground_point(sx, sy) {
                let cx =
                    p.x.clamp(self.target.x - max_radius, self.target.x + max_radius);
                let cz =
                    p.z.clamp(self.target.z - max_radius, self.target.z + max_radius);
                min_x = min_x.min(cx);
                max_x = max_x.max(cx);
                min_z = min_z.min(cz);
                max_z = max_z.max(cz);
            }
        }
        [min_x, min_z, max_x, max_z]
    }
}
