//! A real water meter, showing 1603.1476. Also used by the self-test of the device.
//!
//! Photo by Judgefloro, under CC0: "0247jfSanta Maria Bulacan Roads Landmarksfvf 43.jpg" of Wikimedia Commons,
//! cut and scaled to what the cameras give. The photos of `jpeg/tests/files` come from it too.

use meter_vision::{Aligner, Image, Marker, Region, Transform, extract};

pub const PHOTO: &[u8] = include_bytes!("watermeter.jpg");
/// The same, from a camera on its side: it has to be turned clockwise by 90 degrees.
#[allow(dead_code)]
pub const STANDING: &[u8] = include_bytes!("watermeter-standing.jpg");
pub const WIDTH: usize = 640;
pub const HEIGHT: usize = 480;
pub const VALUE: &str = "1603.1476";

/// The last one is a tenth.
pub const DIGITS: [Region; 6] = [
    region(202, 86, 36, 48),
    region(239, 86, 36, 48),
    region(278, 86, 36, 48),
    region(316, 86, 36, 48),
    region(353, 86, 36, 48),
    region(391, 86, 36, 48),
];
pub const NEEDLES: [Region; 3] =
    [region(392, 273, 136, 136), region(248, 330, 130, 130), region(96, 264, 130, 130)];
/// The logo on the left, and the letters "BH" on the right.
pub const MARKERS: [Region; 2] = [region(122, 120, 50, 44), region(484, 184, 46, 30)];

pub const fn region(x: u16, y: u16, width: u16, height: u16) -> Region {
    Region { x, y, width, height }
}

/// Aligns other photos with this one.
pub fn aligner(photo: &Image) -> Aligner {
    aligner_within(photo, 20)
}

pub fn aligner_within(photo: &Image, reach: u8) -> Aligner {
    let images = MARKERS.map(|area| {
        let size = (usize::from(area.width), usize::from(area.height));
        let mut pixels = vec![0; size.0 * size.1 * 3];
        extract(photo, &Transform::IDENTITY, area, size, &mut pixels);
        pixels
    });
    let markers = core::array::from_fn(|i| {
        let Region { x, y, width, height } = MARKERS[i];
        Marker { image: Image::new(&images[i], width.into(), height.into()).unwrap(), x, y }
    });
    Aligner::new(0.0, markers, (reach, reach)).unwrap()
}
