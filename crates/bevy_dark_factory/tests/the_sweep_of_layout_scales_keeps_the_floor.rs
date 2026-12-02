//! **The control floor cannot be rounded under, at any layout scale the settings allow** (#731).
//!
//! A node's laid height is the difference of two edges taffy rounds to whole device pixels
//! (`taffy`'s `round_layout`: `round(y + h*s) - round(y)`), so an ask of `h` logical px at layout scale `s`
//! lays out at `floor(h*s)/s` or `ceil(h*s)/s`. `style::target_floor_at` asks `ceil(24*s)/s`, a whole number
//! of device pixels, so both roundings reach that pixel and neither is under 24. This is the construction's
//! arithmetic, swept over every scale `settings::SCALE_RANGE` and the design's `layout.ui_scale` can produce.
//!
//! **What fails here.** The lane's first fix asked `24 + 1` logical px; that lays 23.46 px at `s = 0.6395` and
//! 23.90 px at `s = 0.795`, and this sweep would fail it. The whole-device-pixel ask lays at least 24.00001 px
//! at every sample. The tolerance on the floor (`1e-4`) is a hair under one logical px of float noise, not a
//! loosening: a band of any width would show up at the `0.001` step.
//!
//! This test does no layout and spawns nothing — it is `f32` arithmetic, exactly as the floor computes it.

/// **How far under 24 px a laid height may read and still be the floor**, logical px: `f32` at this
/// magnitude carries about 1e-6, so `1e-4` is a hundred times the float's own error and a rounding band
/// narrower than it cannot hide at the `0.001` sweep step.
const FLOOR_SLACK_PX: f32 = 1e-4;

/// **How far over the floor's ask a laid height may read**, logical px, over and above one device pixel: the
/// same float-noise allowance. One device pixel is `1/s`; anything a control asks past `24 + 1/s` means the
/// floor itself grew, which #731 forbids.
const CEILING_SLACK_PX: f32 = 1e-3;

/// **The layout scales the settings can produce**: `settings::SCALE_RANGE` (0.5 to 3.0) times the design's
/// `metrics.layout.ui_scale` (1.2) times a window scale factor, which is what puts the range this test
/// sweeps at 0.6 to 6.0. The window factor is the display's, and 5.0 is past any display the editor ships on.
const SCALES: (f32, f32) = (0.6, 6.0);

/// The sweep's step, so `0.6..6.0` is 5,401 samples: fine enough that a rounding band under a hundredth of a
/// logical px wide is caught.
const SCALE_STEP: f32 = 0.001;

/// **The edge fractional offsets a rounding is checked at**: taffy rounds `y` and `y + h*s`, and `y`'s own
/// fractional part picks which side of the ask the laid height falls. A quarter apart covers every rounding
/// outcome (each of the two `round`s lands on a different side at each offset).
const OFFSETS: [f32; 4] = [0.0, 0.25, 0.5, 0.75];

/// **Taffy's rounding of one edge** (`taffy`'s `round` = `(value + 0.5).floor()`), in `f32` as the layout
/// does it: a laid node's height is `round(y + h*s) - round(y)`.
fn round_edge(value: f32) -> f32 {
    (value + 0.5).floor()
}

/// **The two laid heights an ask of `h` at scale `s` can take**, logical px, over every offset: the extreme
/// short and the extreme long.
fn laid_extremes(h: f32, s: f32) -> (f32, f32) {
    let span = h * s;
    let mut shortest = f32::INFINITY;
    let mut longest = f32::NEG_INFINITY;
    for offset in OFFSETS {
        let y = offset;
        let laid = round_edge(y + span) - round_edge(y);
        let logical = laid / s;
        shortest = shortest.min(logical);
        longest = longest.max(logical);
    }
    (shortest, longest)
}

/// **The whole-device-pixel ask keeps the floor and never grows a whole logical pixel over it**, at every
/// scale from 0.6 to 6.0 in steps of 0.001.
#[test]
fn the_sweep_of_layout_scales_keeps_the_floor() {
    let floor = bevy_dark_factory::style::target_px();
    let mut under: Vec<String> = Vec::new();
    let mut over: Vec<String> = Vec::new();
    let mut nearest_above = f32::INFINITY;
    let mut nearest_below = f32::INFINITY;
    let mut worst = f32::INFINITY;
    let mut samples = 0usize;
    let mut s = SCALES.0;
    while s <= SCALES.1 {
        samples += 1;
        // The scale's `target * s`, as the floor computes it: how near an integer it comes is what the
        // floor's `TARGET_ROUNDING_TOL_PX` must not mistake for a real pixel boundary.
        let scaled = floor * s;
        nearest_above = nearest_above.min(scaled.ceil() - scaled);
        nearest_below = nearest_below.min(scaled - scaled.floor());
        let ask = bevy_dark_factory::style::target_floor_at(s);
        let (shortest, _) = laid_extremes(ask, s);
        if shortest < floor - FLOOR_SLACK_PX {
            under.push(format!("s = {s:.4}: {ask} asks, lays {shortest}"));
        }
        if ask > floor + 1.0 / s + CEILING_SLACK_PX {
            over.push(format!("s = {s:.4}: {ask} asks, more than one device pixel over {floor}"));
        }
        worst = worst.min(shortest);
        s += SCALE_STEP;
    }
    assert!(samples > 5_000, "the sweep covered {samples} scales, not the 5,401 it should");
    assert!(under.is_empty(), "**the floor is rounded under at {} scale(s):**\n  {}", under.len(), under.join("\n  "));
    assert!(over.is_empty(), "**the ask grows a whole logical pixel over the floor at {} scale(s):**\n  {}", over.len(), over.join("\n  "));
    // The floor is reached, not merely not missed: the worst laid height is at the floor or a hair over it.
    assert!(worst >= floor - FLOOR_SLACK_PX, "the worst laid height over the sweep is {worst}, under the {floor} px floor");
    // **The floor's tolerance is safe at both edges of the sweep's near-integers**: it must be at least the
    // closest `target * s` lands above an integer (or it would over-ask by a device pixel) and under the
    // closest it lands below one (or it would under-ask). The doc comment on the constant states both.
    assert!(
        nearest_above >= 1e-6,
        "`target * s` comes {nearest_above} above an integer, closer than `TARGET_ROUNDING_TOL_PX` can be told apart from a real pixel boundary"
    );
    assert!(
        nearest_below > 1e-5,
        "`target * s` comes {nearest_below} below an integer, and `TARGET_ROUNDING_TOL_PX` (1e-5) would cross that boundary"
    );
}

/// **The lane's `+1` rule is not the floor**, and this test says so by measuring it: swept over the whole
/// range, asking `floor + 1` lays under 24 at many scales, and two of them — `s = 0.6395` and `s = 0.795` —
/// are asserted by name. A test that would pass the old rule checks nothing, so the old rule is swept here and
/// must fail, while the whole-device-pixel ask at the same scales must not.
#[test]
fn one_logical_pixel_over_the_floor_is_roundable_under_it() {
    let floor = bevy_dark_factory::style::target_px();
    let slack_rule = floor + 1.0;
    // The whole range, not only the two named bands: the old rule fails somewhere, so it cannot sneak back.
    let mut bands = 0usize;
    let mut s = SCALES.0;
    while s <= SCALES.1 {
        let (shortest, _) = laid_extremes(slack_rule, s);
        if shortest < floor - FLOOR_SLACK_PX {
            bands += 1;
        }
        s += SCALE_STEP;
    }
    assert!(bands > 0, "the `+1` rule laid under the floor at no scale, so this test no longer distinguishes the two rules");
    for band in [0.6395f32, 0.795] {
        let s = nearest_scale(band);
        let (shortest, _) = laid_extremes(slack_rule, s);
        assert!(
            shortest < floor - FLOOR_SLACK_PX,
            "the `+1` rule was expected to lay under the floor at s = {s:.4}, and it lays {shortest}"
        );
        let (fixed, _) = laid_extremes(bevy_dark_factory::style::target_floor_at(s), s);
        assert!(fixed >= floor - FLOOR_SLACK_PX, "the whole-device-pixel ask lays {fixed} at s = {s:.4}, under the floor");
    }
}

/// **The sweep's scale nearest `target`**, stepped to the [`SCALE_STEP`] the sweep uses, so a named band is
/// the sample the sweep actually visits.
fn nearest_scale(target: f32) -> f32 {
    let steps = ((target - SCALES.0) / SCALE_STEP).round();
    SCALES.0 + steps * SCALE_STEP
}
