//! Resolve the actual dock icon in physical desktop pixels, including a
//! reveal already in progress. This module never paints another window.
use super::{air, px, rect, Island, Overlay, Rect, Slot};

// Inverse of Pose::pinned_local. During a resize the dock is clipped
// around its anchor. Individual icon slots do not stretch with that clip.
fn icon_rect(button: Rect, target: Rect, current: Rect, anchor: (f32, f32), pose: air::Pose) -> Rect {
    let page = rect(current.x + (current.w - target.w) * anchor.0, current.y + (current.h - target.h) * anchor.1, target.w, target.h);
    let visual = pose.bounds(page, anchor);
    rect(visual.x + (button.x - target.x) * pose.sx, visual.y + (button.y - target.y) * pose.sy, button.w * pose.sx, button.h * pose.sy)
}

impl Overlay {
    // The title-bar minimize button also works when the dock is hidden.
    // Use its resting layout, never the translated off-screen position.
    pub(crate) fn resting_icon(&self, id: &str) -> Option<Rect> {
        let bar = self.surface(Slot::Bar(Island::Apps))?;
        let icon = bar.page.out.sprites.iter().find(|s| s.magnify && s.key == id)?;
        let r = px(icon.r.offset(bar.rect.x, bar.rect.y), self.scale);
        (r.cx() >= 0. && r.cy() >= 0. && r.cx() < self.m.w as f32 && r.cy() < self.m.h as f32).then(|| r.offset(self.m.x as f32, self.m.y as f32))
    }

    pub(crate) fn launch_origin(&self, id: &str, direct: Option<Rect>) -> Option<Rect> {
        if self.kept_off || self.demo.is_some() || !self.side.shows(Island::Apps) {
            return None;
        }
        let bar = self.surface(Slot::Bar(Island::Apps))?;
        let source = bar.page.out.sprites.iter().find(|s| s.key == id).map(|s| s.r.offset(bar.rect.x, bar.rect.y)).or(direct)?;
        let mut r = px(source, self.scale);
        r.x += bar.page.sprite_shift(id, self.input_at);
        let pose = self.input_pose(Island::Apps, self.input_at);
        if !pose.accepts_input() {
            return None;
        }
        if pose != air::Pose::REST || !bar.glass.settled(self.input_at) {
            r = icon_rect(r, px(bar.rect, self.scale), bar.glass.shape(self.input_at).rect, bar.glass.anchor(), pose);
        }
        (r.w > 1. && r.h > 1. && r.cx() >= 0. && r.cx() < self.m.w as f32 && r.cy() >= 0. && r.cy() < self.m.h as f32).then(|| r.offset(self.m.x as f32, self.m.y as f32))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pressing_mid_reveal_uses_the_rendered_icon_not_its_resting_slot() {
        let target = rect(330., 800., 510., 72.);
        let current = rect(360., 810., 450., 72.);
        let button = rect(440., 818., 36., 36.);
        let pose = air::Pose { x: 4., y: 18., sx: 0.94, sy: 0.85, opacity: 0.5 };
        let anchor = (0.5, 1.);
        let actual = icon_rect(button, target, current, anchor, pose);
        let point = pose.pinned_local(current, target, anchor, (actual.cx(), actual.cy()), (target.w, target.h)).unwrap();
        assert!((point.0 + target.x - button.cx()).abs() < 0.001);
        assert!((point.1 + target.y - button.cy()).abs() < 0.001);
    }
}
