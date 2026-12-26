use super::*;

const WIDTH: usize = 960;
const HEIGHT: usize = 540;

type Pose = [f32; 4];

fn speck(x: i32, y: i32) -> f32 {
    let mixed = x.wrapping_mul(374_761_393) ^ y.wrapping_mul(668_265_263);
    let mixed = (mixed ^ (mixed >> 13)).wrapping_mul(1_274_126_177);
    f32::from(u8::try_from((mixed >> 16) & 0xff).unwrap())
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "a synthetic picture"
)]
fn scenery(x: f32, y: f32, grain: f32) -> f32 {
    let (x, y) = (x / grain, y / grain);
    let (left, top) = (x.floor(), y.floor());
    let ease = |part: f32| part * part * (3.0 - 2.0 * part);
    let (across, down) = (ease(x - left), ease(y - top));
    let (left, top) = (left as i32, top as i32);
    let above = speck(left, top) * (1.0 - across) + speck(left + 1, top) * across;
    let below = speck(left, top + 1) * (1.0 - across) + speck(left + 1, top + 1) * across;
    above * (1.0 - down) + below * down
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "a synthetic picture"
)]
fn filmed([x, y, turn, growth]: Pose, place: f32) -> Vec<u8> {
    let (sin, cos) = turn.sin_cos();
    let size = growth.exp();
    let mut picture = Vec::with_capacity(WIDTH * HEIGHT);
    for row in 0..HEIGHT {
        for column in 0..WIDTH {
            let across = column as f32 + 0.5 - WIDTH as f32 / 2.0 - x;
            let down = row as f32 + 0.5 - HEIGHT as f32 / 2.0 - y;
            let from = [
                (across * cos + down * sin) / size + place,
                (down * cos - across * sin) / size,
            ];
            let value =
                scenery(from[0], from[1], 40.0) * 0.6 + scenery(from[0], from[1], 11.0) * 0.4;
            picture.push(value as u8);
        }
    }
    picture
}

fn tracked(pictures: &[Vec<u8>], rotation: i32) -> Vec<Option<CameraMove>> {
    let mut tracker = CameraTracker::new((WIDTH, HEIGHT), rotation);
    for (at, picture) in (0..).zip(pictures) {
        tracker.push(TimeCode::from_millis(at * 33), picture, WIDTH);
    }
    let frames = tracker.finish();
    assert_eq!(frames.len(), pictures.len());
    frames.iter().map(|frame| frame.moved).collect()
}

fn error(found: CameraMove, [x, y, turn, growth]: Pose) -> f32 {
    let half = 550.0;
    #[expect(clippy::cast_precision_loss, reason = "a small picture")]
    let width = WIDTH as f32;
    (found.x * width - x).hypot(found.y * width - y)
        + half * ((found.turn - turn).abs() + (found.growth - growth).abs())
}

const STEPS: [Pose; 5] = [
    [6.0, -3.5, 0.004, 0.0],
    [-14.2, 9.1, -0.011, 0.006],
    [0.8, 0.3, 0.002, -0.004],
    [55.0, -31.0, 0.03, 0.0],
    [-3.3, 0.0, 0.0, 0.0],
];

#[test]
fn a_known_movement_is_measured_to_a_fraction_of_a_pixel() {
    for step in STEPS {
        let moved = tracked(&[filmed([0.0; 4], 0.0), filmed(step, 0.0)], 0);
        let off = error(moved[1].unwrap(), step);
        assert!(off < 0.6, "{step:?}: {off} of {moved:?}");
    }
}

#[test]
fn a_phone_held_upright_moves_in_its_own_directions() {
    let [x, y, turn, growth] = STEPS[0];
    let pictures = [filmed([0.0; 4], 0.0), filmed(STEPS[0], 0.0)];
    #[expect(clippy::cast_precision_loss, reason = "a small picture")]
    let taller = WIDTH as f32 / HEIGHT as f32;
    for (rotation, x, y) in [(90, -y, x), (180, -x, -y), (-90, y, -x)] {
        let unit = if rotation == 180 { 1.0 } else { 1.0 / taller };
        let moved = tracked(&pictures, rotation)[1].unwrap();
        let found = CameraMove {
            x: moved.x * unit,
            y: moved.y * unit,
            ..moved
        };
        assert!(error(found, [x, y, turn, growth]) < 0.6, "{rotation}");
    }
}

#[test]
fn someone_who_walks_past_is_not_taken_for_the_camera() {
    let step = STEPS[0];
    let mut pictures = [filmed([0.0; 4], 0.0), filmed(step, 0.0)];
    let person = [
        filmed([0.0; 4], 5000.0),
        filmed([25.0, 2.0, 0.0, 0.0], 5000.0),
    ];
    for (picture, person) in pictures.iter_mut().zip(&person) {
        for row in 80..HEIGHT {
            let part = row * WIDTH + 300..row * WIDTH + 660;
            picture[part.clone()].copy_from_slice(&person[part]);
        }
    }
    let off = error(tracked(&pictures, 0)[1].unwrap(), step);
    assert!(off < 1.0, "{off}");
}

#[test]
fn noise_and_changing_light_leave_a_still_camera_still() {
    let picture = filmed([0.0; 4], 0.0);
    let noisy: Vec<Vec<u8>> = (0..6_i32)
        .map(|frame| {
            let light = u8::try_from(frame * 3).unwrap();
            let noise = |index: usize| {
                let place = i32::try_from(index).unwrap();
                (speck(place, frame) / 16.0).round()
            };
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "small noise"
            )]
            picture
                .iter()
                .enumerate()
                .map(|(index, value)| value.saturating_add(light + noise(index) as u8))
                .collect()
        })
        .collect();
    let moved = tracked(&noisy, 0);
    for found in &moved[1..] {
        assert!(error(found.unwrap(), [0.0; 4]) < 0.3, "{found:?}");
    }
}

#[test]
fn a_cut_is_a_break_and_a_flash_or_a_flat_picture_is_not() {
    let first = |index: f32| filmed([index * 2.0, 0.0, 0.0, 0.0], 0.0);
    let other = |index: f32| filmed([0.0, index * 3.0, 0.0, 0.0], 9000.0);
    let white = vec![250; WIDTH * HEIGHT];
    let cut = tracked(
        &[first(0.0), first(1.0), other(0.0), other(1.0), other(2.0)],
        0,
    );
    assert!(cut[1].is_some() && cut[2].is_none());
    assert!(error(cut[3].unwrap(), [0.0, 3.0, 0.0, 0.0]) < 0.3);
    let flash = tracked(&[first(0.0), white.clone(), first(2.0)], 0);
    for found in &flash[1..] {
        assert!(error(found.unwrap(), [2.0, 0.0, 0.0, 0.0]) < 0.3);
    }
    let flat = tracked(&[white.clone(), white.clone(), white], 0);
    assert_eq!(flat[1..], [Some(CameraMove::default()); 2]);
}
