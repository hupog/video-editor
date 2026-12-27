use super::montage::{Cut, Medium, Montage, Shown};
use domain::{FrameRate, Speed, TICKS_PER_SECOND, TimeCode};
use std::fmt::Write;
use std::path::Path;

const TITLE_EFFECT: &str =
    ".../Titles.localized/Bumper:Opener.localized/Basic Title.localized/Basic Title.moti";
const STILL: TimeCode = TimeCode::from_millis(3_600_000);

fn escaped(text: &str) -> String {
    let mut safe = String::with_capacity(text.len());
    for letter in text.chars() {
        match letter {
            '&' => safe.push_str("&amp;"),
            '<' => safe.push_str("&lt;"),
            '>' => safe.push_str("&gt;"),
            '"' => safe.push_str("&quot;"),
            '\n' => safe.push_str("&#10;"),
            letter if letter.is_control() || ('\u{fffe}'..='\u{ffff}').contains(&letter) => {}
            letter => safe.push(letter),
        }
    }
    safe
}

fn address(path: &Path) -> String {
    let path = path.to_string_lossy().replace('\\', "/");
    let path = match path.strip_prefix("//?/UNC/") {
        Some(share) => format!("//{share}"),
        None => path.strip_prefix("//?/").unwrap_or(&path).to_owned(),
    };
    let mut address = String::from(if path.starts_with("//") {
        "file:"
    } else if path.starts_with('/') {
        "file://"
    } else {
        "file:///"
    });
    let written = path.bytes().enumerate().map(|(position, byte)| {
        let is_drive = position == 1 && byte == b':';
        if byte.is_ascii_alphanumeric() || b"-._~/".contains(&byte) || is_drive {
            char::from(byte).to_string()
        } else {
            format!("%{byte:02X}")
        }
    });
    address.extend(written);
    address
}

fn exact(time: TimeCode) -> String {
    if time == TimeCode::ZERO {
        return "0s".into();
    }
    let (ticks, whole) = (time.ticks(), TICKS_PER_SECOND);
    let common = common_divisor(ticks.unsigned_abs(), whole.unsigned_abs());
    let common = i64::try_from(common).unwrap_or(1);
    if whole == common {
        format!("{}s", ticks / common)
    } else {
        format!("{}/{}s", ticks / common, whole / common)
    }
}

pub(super) const fn common_divisor(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

struct Writer<'a> {
    montage: &'a Montage,
    rate: FrameRate,
    text: String,
    titles: usize,
}

impl Writer<'_> {
    fn line(&mut self, depth: usize, content: std::fmt::Arguments<'_>) {
        self.text.push_str(&"  ".repeat(depth));
        if self.text.write_fmt(content).is_ok() {
            self.text.push('\n');
        }
    }

    fn frames(&self, time: TimeCode) -> String {
        let frame = self.rate.nearest_frame(time);
        if frame == 0 {
            return "0s".into();
        }
        let (num, den) = (i64::from(self.rate.num()), i64::from(self.rate.den()));
        format!("{}/{num}s", frame * den)
    }

    fn resources(&mut self) {
        let (width, height) = self.montage.size.unwrap_or((1920, 1080));
        let frame = self.frames(self.rate.frame_duration());
        self.line(1, format_args!("<resources>"));
        self.line(
            2,
            format_args!(
                "<format id=\"r1\" frameDuration=\"{frame}\" width=\"{width}\" height=\"{height}\" colorSpace=\"1-1-1 (Rec. 709)\"/>"
            ),
        );
        for (medium, position) in self.montage.media.iter().zip(1..) {
            self.medium(medium, position);
        }
        let mut cuts = self.montage.lanes.iter().flat_map(|lane| &lane.cuts);
        if cuts.any(|cut| matches!(cut.shown, Shown::Title(_))) {
            self.line(
                2,
                format_args!("<effect id=\"title\" name=\"Basic Title\" uid=\"{TITLE_EFFECT}\"/>"),
            );
        }
        self.line(1, format_args!("</resources>"));
    }

    fn medium(&mut self, medium: &Medium, position: usize) {
        let (name, place) = (escaped(&medium.name), address(&medium.place));
        let mut about = Vec::new();
        if medium.has_picture {
            let (width, height) = medium.size.unwrap_or((1920, 1080));
            let frame = medium.rate.map_or_else(String::new, |rate| {
                format!(" frameDuration=\"{}/{}s\"", rate.den(), rate.num())
            });
            self.line(
                2,
                format_args!(
                    "<format id=\"f{position}\"{frame} width=\"{width}\" height=\"{height}\"/>"
                ),
            );
            about.push(format!(
                " hasVideo=\"1\" videoSources=\"1\" format=\"f{position}\""
            ));
        }
        if medium.has_sound {
            about.push(" hasAudio=\"1\" audioSources=\"1\" audioChannels=\"2\"".into());
        }
        let about = about.concat();
        let duration = exact(medium.duration.unwrap_or(STILL));
        self.line(
            2,
            format_args!(
                "<asset id=\"a{position}\" name=\"{name}\" start=\"0s\" duration=\"{duration}\"{about}>"
            ),
        );
        self.line(
            3,
            format_args!("<media-rep kind=\"original-media\" src=\"{place}\"/>"),
        );
        self.line(2, format_args!("</asset>"));
    }

    fn local_start(&self, cut: &Cut) -> TimeCode {
        self.rate
            .snap(cut.speed.source_to_timeline(cut.source_start))
    }

    fn cut(&mut self, cut: &Cut, (lane, offset): (i32, TimeCode), inside: &str, depth: usize) {
        let lane = if lane == 0 {
            String::new()
        } else {
            format!(" lane=\"{lane}\"")
        };
        let (offset, start) = (self.frames(offset), self.frames(self.local_start(cut)));
        let (name, duration) = (escaped(&cut.name), self.frames(cut.duration));
        let enabled = if cut.enabled { "" } else { " enabled=\"0\"" };
        let place = format!(
            "{lane} offset=\"{offset}\" name=\"{name}\" start=\"{start}\" duration=\"{duration}\"{enabled}"
        );
        let medium = match &cut.shown {
            Shown::Medium(medium) => *medium,
            Shown::Title(text) => return self.title(text, &place, inside, depth),
        };
        let source = match (cut.has_picture, cut.has_sound) {
            (true, false) => " srcEnable=\"video\"",
            (false, _) => " srcEnable=\"audio\"",
            (true, true) => "",
        };
        self.line(
            depth,
            format_args!("<asset-clip ref=\"a{}\"{place}{source}>", medium + 1),
        );
        if cut.speed != Speed::NORMAL {
            let whole = self.montage.media[medium].duration.unwrap_or(STILL);
            self.line(depth + 1, format_args!("<timeMap>"));
            for value in [TimeCode::ZERO, whole] {
                let (time, value) = (exact(cut.speed.source_to_timeline(value)), exact(value));
                self.line(
                    depth + 2,
                    format_args!("<timept time=\"{time}\" value=\"{value}\" interp=\"linear\"/>"),
                );
            }
            self.line(depth + 1, format_args!("</timeMap>"));
        }
        if cut.has_picture && cut.fills {
            self.line(depth + 1, format_args!("<adjust-conform type=\"fill\"/>"));
        }
        if cut.has_sound && cut.gain_db != 0.0 {
            self.line(
                depth + 1,
                format_args!("<adjust-volume amount=\"{}dB\"/>", cut.gain_db),
            );
        }
        self.text.push_str(inside);
        self.line(depth, format_args!("</asset-clip>"));
    }

    fn title(&mut self, text: &str, place: &str, inside: &str, depth: usize) {
        self.titles += 1;
        let (style, text) = (self.titles, escaped(text));
        self.line(depth, format_args!("<title ref=\"title\"{place}>"));
        self.line(
            depth + 1,
            format_args!("<text><text-style ref=\"ts{style}\">{text}</text-style></text>"),
        );
        self.line(
            depth + 1,
            format_args!(
                "<text-style-def id=\"ts{style}\"><text-style font=\"Helvetica\" fontSize=\"72\" fontColor=\"1 1 1 1\" alignment=\"center\"/></text-style-def>"
            ),
        );
        self.text.push_str(inside);
        self.line(depth, format_args!("</title>"));
    }

    fn anchored(
        &mut self,
        (from, to): (TimeCode, TimeCode),
        local: TimeCode,
        last: bool,
    ) -> String {
        let within = |at: TimeCode| from <= at && (at < to || last);
        let kept = std::mem::take(&mut self.text);
        let montage = self.montage;
        for lane in montage.lanes.iter().filter(|lane| lane.number != 0) {
            for cut in lane.cuts.iter().filter(|cut| within(cut.start)) {
                self.cut(cut, (lane.number, local + cut.start - from), "", 7);
            }
        }
        for (at, label) in montage.markers.iter().filter(|(at, _)| within(*at)) {
            let at = self.frames(local + *at - from);
            let (frame, label) = (self.frames(self.rate.frame_duration()), escaped(label));
            self.line(
                7,
                format_args!("<marker start=\"{at}\" duration=\"{frame}\" value=\"{label}\"/>"),
            );
        }
        std::mem::replace(&mut self.text, kept)
    }

    fn gap(&mut self, from: TimeCode, to: TimeCode, last: bool) {
        let inside = self.anchored((from, to), TimeCode::ZERO, last);
        let (offset, duration) = (self.frames(from), self.frames(to - from));
        self.line(
            6,
            format_args!(
                "<gap name=\"Gap\" offset=\"{offset}\" start=\"0s\" duration=\"{duration}\">"
            ),
        );
        self.text.push_str(&inside);
        self.line(6, format_args!("</gap>"));
    }

    fn spine(&mut self, whole: TimeCode) {
        let montage = self.montage;
        let main = montage.lanes.iter().find(|lane| lane.number == 0);
        let cuts = main.map_or(&[][..], |lane| &lane.cuts);
        let mut at = TimeCode::ZERO;
        for (position, cut) in cuts.iter().enumerate() {
            if cut.start > at {
                self.gap(at, cut.start, false);
            }
            at = cut.end();
            let last = position + 1 == cuts.len() && at >= whole;
            let inside = self.anchored((cut.start, at), self.local_start(cut), last);
            self.cut(cut, (0, cut.start), &inside, 6);
        }
        if whole > at {
            self.gap(at, whole, true);
        }
    }
}

pub(super) fn written(montage: &Montage) -> String {
    let mut writer = Writer {
        montage,
        rate: montage.rate.unwrap_or(FrameRate::FPS_30),
        text: String::new(),
        titles: 0,
    };
    let ends = montage.lanes.iter().flat_map(|lane| &lane.cuts);
    let whole = ends.map(Cut::end).max().unwrap_or_default();
    let name = escaped(&montage.name);
    writer.text.push_str(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE fcpxml>\n<fcpxml version=\"1.9\">\n",
    );
    writer.resources();
    let duration = writer.frames(whole);
    writer.line(1, format_args!("<library>"));
    writer.line(2, format_args!("<event name=\"{name}\">"));
    writer.line(3, format_args!("<project name=\"{name}\">"));
    writer.line(
        4,
        format_args!(
            "<sequence format=\"r1\" duration=\"{duration}\" tcStart=\"0s\" tcFormat=\"NDF\" audioLayout=\"stereo\" audioRate=\"48k\">"
        ),
    );
    writer.line(5, format_args!("<spine>"));
    writer.spine(whole);
    writer.line(5, format_args!("</spine>"));
    writer.line(4, format_args!("</sequence>"));
    writer.line(3, format_args!("</project>"));
    writer.line(2, format_args!("</event>"));
    writer.line(1, format_args!("</library>"));
    writer.line(0, format_args!("</fcpxml>"));
    writer.text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_on_a_shared_folder_keeps_its_server() {
        for (path, written) in [
            (
                r"\\?\UNC\server\share\a b.mov",
                "file://server/share/a%20b.mov",
            ),
            (r"\\server\share\a.mov", "file://server/share/a.mov"),
        ] {
            assert_eq!(address(Path::new(path)), written);
        }
    }
}
