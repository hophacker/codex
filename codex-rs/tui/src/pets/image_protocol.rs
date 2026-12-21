use std::fs;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;
use std::str::FromStr;

use anyhow::Context;
use anyhow::Result;
use anyhow::bail;
use base64::Engine as _;
use base64::engine::general_purpose;
use crossterm::cursor::MoveTo;
use crossterm::queue;
use image::imageops::FilterType;
use ratatui::layout::Rect;

use super::sixel;
use crate::terminal_capabilities::images::wrap_graphics_command;

const ESC: &str = "\x1b";
const ST: &str = "\x1b\\";
const KITTY_CHUNK_SIZE: usize = 4096;
const SIXEL_CACHE_VERSION: &str = "v2";
pub(crate) use crate::terminal_capabilities::images::ImageProtocol;
pub(crate) use crate::terminal_capabilities::images::PetImageSupport;
#[cfg(test)]
pub(crate) use crate::terminal_capabilities::images::PetImageUnsupportedReason;
pub(crate) use crate::terminal_capabilities::images::detect_pet_image_support;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProtocolSelection {
    Auto,
    Kitty,
    Sixel,
}

impl ProtocolSelection {
    pub(crate) fn resolve(self) -> PetImageSupport {
        match self {
            Self::Kitty => PetImageSupport::Supported(ImageProtocol::Kitty),
            Self::Sixel => PetImageSupport::Supported(ImageProtocol::Sixel),
            Self::Auto => detect_pet_image_support(),
        }
    }
}

impl FromStr for ProtocolSelection {
    type Err = anyhow::Error;

    fn from_str(value: &str) -> Result<Self> {
        match value {
            "auto" => Ok(Self::Auto),
            "kitty" => Ok(Self::Kitty),
            "sixel" => Ok(Self::Sixel),
            other => bail!("unknown protocol {other}; expected auto, kitty, or sixel"),
        }
    }
}

pub fn kitty_delete_image(image_id: u32) -> String {
    wrap_graphics_command(&format!("{ESC}_Ga=d,d=I,i={image_id},q=2;{ST}"))
}

#[derive(Clone, Copy)]
pub(crate) enum KittyPlacement {
    Cursor(u32),
    Virtual(u32),
}

// Kitty indexes virtual rows by position in gen/rowcolumn-diacritics.txt.
#[rustfmt::skip]
const KITTY_ROW_MARKS: &[char] = &[
    '\u{305}', '\u{30d}', '\u{30e}', '\u{310}', '\u{312}', '\u{33d}', '\u{33e}', '\u{33f}',
    '\u{346}', '\u{34a}', '\u{34b}', '\u{34c}', '\u{350}', '\u{351}', '\u{352}', '\u{357}',
    '\u{35b}', '\u{363}', '\u{364}', '\u{365}', '\u{366}', '\u{367}', '\u{368}', '\u{369}',
    '\u{36a}', '\u{36b}', '\u{36c}', '\u{36d}', '\u{36e}', '\u{36f}', '\u{483}', '\u{484}',
    '\u{485}', '\u{486}', '\u{487}', '\u{592}', '\u{593}', '\u{594}', '\u{595}', '\u{597}',
    '\u{598}', '\u{599}', '\u{59c}', '\u{59d}', '\u{59e}', '\u{59f}', '\u{5a0}', '\u{5a1}',
    '\u{5a8}', '\u{5a9}', '\u{5ab}', '\u{5ac}', '\u{5af}', '\u{5c4}', '\u{610}', '\u{611}',
    '\u{612}', '\u{613}', '\u{614}', '\u{615}', '\u{616}', '\u{617}', '\u{657}', '\u{658}',
    '\u{659}', '\u{65a}', '\u{65b}', '\u{65d}', '\u{65e}', '\u{6d6}', '\u{6d7}', '\u{6d8}',
    '\u{6d9}', '\u{6da}', '\u{6db}', '\u{6dc}', '\u{6df}', '\u{6e0}', '\u{6e1}', '\u{6e2}',
    '\u{6e4}', '\u{6e7}', '\u{6e8}', '\u{6eb}', '\u{6ec}', '\u{730}', '\u{732}', '\u{733}',
    '\u{735}', '\u{736}', '\u{73a}', '\u{73d}', '\u{73f}', '\u{740}', '\u{741}', '\u{743}',
    '\u{745}', '\u{747}', '\u{749}', '\u{74a}', '\u{7eb}', '\u{7ec}', '\u{7ed}', '\u{7ee}',
    '\u{7ef}', '\u{7f0}', '\u{7f1}', '\u{7f3}', '\u{816}', '\u{817}', '\u{818}', '\u{819}',
    '\u{81b}', '\u{81c}', '\u{81d}', '\u{81e}', '\u{81f}', '\u{820}', '\u{821}', '\u{822}',
    '\u{823}', '\u{825}', '\u{826}', '\u{827}', '\u{829}', '\u{82a}', '\u{82b}', '\u{82c}',
    '\u{82d}', '\u{951}', '\u{953}', '\u{954}', '\u{f82}', '\u{f83}', '\u{f86}', '\u{f87}',
    '\u{135d}', '\u{135e}', '\u{135f}', '\u{17dd}', '\u{193a}', '\u{1a17}', '\u{1a75}', '\u{1a76}',
    '\u{1a77}', '\u{1a78}', '\u{1a79}', '\u{1a7a}', '\u{1a7b}', '\u{1a7c}', '\u{1b6b}', '\u{1b6d}',
    '\u{1b6e}', '\u{1b6f}', '\u{1b70}', '\u{1b71}', '\u{1b72}', '\u{1b73}', '\u{1cd0}', '\u{1cd1}',
    '\u{1cd2}', '\u{1cda}', '\u{1cdb}', '\u{1ce0}', '\u{1dc0}', '\u{1dc1}', '\u{1dc3}', '\u{1dc4}',
    '\u{1dc5}', '\u{1dc6}', '\u{1dc7}', '\u{1dc8}', '\u{1dc9}', '\u{1dcb}', '\u{1dcc}', '\u{1dd1}',
    '\u{1dd2}', '\u{1dd3}', '\u{1dd4}', '\u{1dd5}', '\u{1dd6}', '\u{1dd7}', '\u{1dd8}', '\u{1dd9}',
    '\u{1dda}', '\u{1ddb}', '\u{1ddc}', '\u{1ddd}', '\u{1dde}', '\u{1ddf}', '\u{1de0}', '\u{1de1}',
    '\u{1de2}', '\u{1de3}', '\u{1de4}', '\u{1de5}', '\u{1de6}', '\u{1dfe}', '\u{20d0}', '\u{20d1}',
    '\u{20d4}', '\u{20d5}', '\u{20d6}', '\u{20d7}', '\u{20db}', '\u{20dc}', '\u{20e1}', '\u{20e7}',
    '\u{20e9}', '\u{20f0}', '\u{2cef}', '\u{2cf0}', '\u{2cf1}', '\u{2de0}', '\u{2de1}', '\u{2de2}',
    '\u{2de3}', '\u{2de4}', '\u{2de5}', '\u{2de6}', '\u{2de7}', '\u{2de8}', '\u{2de9}', '\u{2dea}',
    '\u{2deb}', '\u{2dec}', '\u{2ded}', '\u{2dee}', '\u{2def}', '\u{2df0}', '\u{2df1}', '\u{2df2}',
    '\u{2df3}', '\u{2df4}', '\u{2df5}', '\u{2df6}', '\u{2df7}', '\u{2df8}', '\u{2df9}', '\u{2dfa}',
    '\u{2dfb}', '\u{2dfc}', '\u{2dfd}', '\u{2dfe}', '\u{2dff}', '\u{a66f}', '\u{a67c}', '\u{a67d}',
    '\u{a6f0}', '\u{a6f1}', '\u{a8e0}', '\u{a8e1}', '\u{a8e2}', '\u{a8e3}', '\u{a8e4}', '\u{a8e5}',
    '\u{a8e6}', '\u{a8e7}', '\u{a8e8}', '\u{a8e9}', '\u{a8ea}', '\u{a8eb}', '\u{a8ec}', '\u{a8ed}',
    '\u{a8ee}', '\u{a8ef}', '\u{a8f0}', '\u{a8f1}', '\u{aab0}', '\u{aab2}', '\u{aab3}', '\u{aab7}',
    '\u{aab8}', '\u{aabe}', '\u{aabf}', '\u{aac1}', '\u{fe20}', '\u{fe21}', '\u{fe22}', '\u{fe23}',
    '\u{fe24}', '\u{fe25}', '\u{fe26}', '\u{10a0f}', '\u{10a38}', '\u{1d185}', '\u{1d186}', '\u{1d187}',
    '\u{1d188}', '\u{1d189}', '\u{1d1aa}', '\u{1d1ab}', '\u{1d1ac}', '\u{1d1ad}', '\u{1d242}', '\u{1d243}',
    '\u{1d244}',
];

impl KittyPlacement {
    pub(crate) const MAX_VIRTUAL_ROWS: u16 = KITTY_ROW_MARKS.len() as u16;

    pub(crate) fn draw(
        self,
        writer: &mut impl Write,
        area: Rect,
        payload: &[u8],
    ) -> std::io::Result<()> {
        queue!(writer, MoveTo(area.x, area.y))?;
        writer.write_all(payload)?;
        if let KittyPlacement::Virtual(id) = self {
            // tmux moves these cells with the pane. Kitty inherits subsequent columns in each row.
            let [_, r, g, b] = id.to_be_bytes();
            write!(writer, "\x1b[38;2;{r};{g};{b}m")?;
            let remaining_cells = "\u{10eeee}".repeat(usize::from(area.width.saturating_sub(1)));
            for (y, mark) in (area.y..area.bottom()).zip(KITTY_ROW_MARKS) {
                queue!(writer, MoveTo(area.x, y))?;
                write!(writer, "\u{10eeee}{mark}{remaining_cells}")?;
            }
            writer.write_all(b"\x1b[39m")?;
        }
        Ok(())
    }
}

pub(crate) fn kitty_move_image(id: u32, area: ratatui::layout::Rect) -> String {
    let (columns, rows) = (area.width, area.height);
    // Lowercase i removes placements but keeps the uploaded pixel data.
    wrap_graphics_command(&format!(
        "{ESC}_Ga=d,d=i,i={id},q=2;{ST}{ESC}_Ga=p,i={id},c={columns},r={rows},C=1,q=2;{ST}"
    ))
}

pub fn kitty_transmit_png_with_id(
    path: &Path,
    columns: u16,
    rows: u16,
    placement: KittyPlacement,
) -> Result<String> {
    let png = fs::read(path).with_context(|| format!("read {}", path.display()))?;
    kitty_transmit_png_bytes(&png, columns, rows, placement)
}

pub(crate) fn kitty_transmit_png_bytes(
    png: &[u8],
    columns: u16,
    rows: u16,
    placement: KittyPlacement,
) -> Result<String> {
    let payload = general_purpose::STANDARD.encode(png);
    let chunks = payload
        .as_bytes()
        .chunks(KITTY_CHUNK_SIZE)
        .collect::<Vec<_>>();

    let mut command = String::new();
    for (index, chunk) in chunks.iter().enumerate() {
        let chunk = std::str::from_utf8(chunk).context("base64 payload is not valid UTF-8")?;
        let has_more = index + 1 < chunks.len();
        let more_flag = u8::from(has_more);
        let packet = if index == 0 {
            let image_id = kitty_image_id_arg(placement);
            format!(
                "{ESC}_Ga=T,t=d,f=100,c={columns},r={rows},q=2{image_id},m={more_flag},C=1;{chunk}{ST}",
            )
        } else {
            format!("{ESC}_Gm={more_flag},q=2;{chunk}{ST}")
        };
        // A single DCS containing the entire PNG can exceed tmux's input-buffer-size.
        command.push_str(&wrap_graphics_command(&packet));
    }

    Ok(command)
}

pub fn kitty_transmit_png_file_with_id(
    path: &Path,
    columns: u16,
    rows: u16,
    placement: KittyPlacement,
) -> Result<String> {
    let path = path
        .canonicalize()
        .with_context(|| format!("canonicalize {}", path.display()))?;
    let payload = general_purpose::STANDARD.encode(path.to_string_lossy().as_bytes());
    let image_id = kitty_image_id_arg(placement);
    let command =
        format!("{ESC}_Ga=T,t=f,f=100,c={columns},r={rows},q=2{image_id},C=1;{payload}{ST}");

    Ok(wrap_graphics_command(&command))
}

fn kitty_image_id_arg(placement: KittyPlacement) -> String {
    match placement {
        KittyPlacement::Cursor(id) => format!(",i={id}"),
        KittyPlacement::Virtual(id) => format!(",i={id},U=1"),
    }
}

pub fn sixel_frame(frame_path: &Path, cache_dir: &Path, height_px: u16) -> Result<PathBuf> {
    fs::create_dir_all(cache_dir).with_context(|| format!("create {}", cache_dir.display()))?;

    let stem = frame_path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .context("frame path has no valid file stem")?;
    let path = cache_dir.join(format!("{stem}_h{height_px}_{SIXEL_CACHE_VERSION}.six"));
    if path.exists() {
        return Ok(path);
    }

    let frame =
        image::open(frame_path).with_context(|| format!("read {}", frame_path.display()))?;
    let height = u32::from(height_px).max(1);
    let width = ((u64::from(frame.width()) * u64::from(height)) / u64::from(frame.height()))
        .try_into()
        .unwrap_or(u32::MAX)
        .max(1);
    let rgba = frame.resize(width, height, FilterType::Lanczos3).to_rgba8();
    let (width, height) = rgba.dimensions();
    let sixel = sixel::encode_rgba(&rgba.into_raw(), width, height)?;

    fs::write(&path, sixel).with_context(|| format!("write {}", path.display()))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use serial_test::serial;

    use super::*;

    use crate::terminal_capabilities::images::tests::EnvVarGuard;

    #[test]
    #[serial]
    fn kitty_png_transmission_encodes_inline_data() {
        let _guard = EnvVarGuard::new("TMUX", /*value*/ None);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("frame.png");
        fs::write(&path, b"png").unwrap();

        let command = kitty_transmit_png_with_id(
            &path,
            /*columns*/ 4,
            /*rows*/ 3,
            KittyPlacement::Cursor(7),
        )
        .unwrap();

        assert!(command.starts_with("\x1b_Ga=T,t=d,f=100,c=4,r=3,q=2,i=7,m=0,C=1;"));
        assert!(command.contains("cG5n"));
        assert!(command.ends_with("\x1b\\"));

        // Base64 encoding expands this payload to three chunks.
        fs::write(&path, vec![0; 2 * KITTY_CHUNK_SIZE]).unwrap();
        let command = kitty_transmit_png_with_id(
            &path,
            /*columns*/ 4,
            /*rows*/ 3,
            KittyPlacement::Cursor(7),
        )
        .unwrap();
        let headers = command
            .split("\x1b_G")
            .skip(1)
            .map(|chunk| chunk.split_once(';').unwrap().0)
            .collect::<Vec<_>>();
        insta::assert_snapshot!(headers.join("\n"), @r"
        a=T,t=d,f=100,c=4,r=3,q=2,i=7,m=1,C=1
        m=1,q=2
        m=0,q=2
        ");
    }

    #[test]
    #[serial]
    fn tmux_passthrough_wraps_and_escapes_control_sequence() {
        let _guard = EnvVarGuard::new("TMUX", Some("session"));
        assert_eq!(
            wrap_graphics_command("\x1b_Gx;\x1b\\"),
            "\x1bPtmux;\x1b\x1b_Gx;\x1b\x1b\\\x1b\\"
        );
    }

    #[test]
    fn virtual_placement_marks_every_row_of_a_tall_preview() {
        let mut output = Vec::new();
        let area = Rect::new(3, 7, 4, 48);
        KittyPlacement::Virtual(1)
            .draw(&mut output, area, b"")
            .unwrap();
        let text = String::from_utf8(output).unwrap();
        assert_eq!(text.matches('\u{10eeee}').count(), 4 * 48);
        assert!(text.contains("\x1b[14;4H\u{10eeee}\u{33e}"));
        assert!(text.contains("\x1b[55;4H\u{10eeee}\u{5a1}"));
    }

    #[test]
    #[serial]
    fn tmux_wraps_each_png_chunk_separately() {
        let _guard = EnvVarGuard::new("TMUX", Some("session"));
        let output = kitty_transmit_png_bytes(
            &vec![0; 2 * KITTY_CHUNK_SIZE],
            48,
            48,
            KittyPlacement::Virtual(7),
        )
        .unwrap();
        assert_eq!(output.matches("\x1bPtmux;").count(), 3);
        assert!(output.contains("i=7,U=1,m=1,C=1"));
        assert!(output.contains("\x1b\x1b_Gm=0,q=2;"));
    }

    #[test]
    fn parses_protocol_selection() {
        assert_eq!(
            "auto".parse::<ProtocolSelection>().unwrap(),
            ProtocolSelection::Auto
        );
        assert_eq!(
            "kitty".parse::<ProtocolSelection>().unwrap(),
            ProtocolSelection::Kitty
        );
        assert_eq!(
            "sixel".parse::<ProtocolSelection>().unwrap(),
            ProtocolSelection::Sixel
        );
    }

    #[test]
    fn auto_protocol_requires_virtual_placements_inside_tmux() {
        const CHILD: &str = "CODEX_TUI_IMAGE_PLACEMENT_CHILD";
        if std::env::var_os(CHILD).is_none() {
            for (key, value) in [("TMUX", "session"), ("TMUX_PANE", "%0")] {
                let status = std::process::Command::new(std::env::current_exe().unwrap())
                    .args(["--exact", "pets::image_protocol::tests::auto_protocol_requires_virtual_placements_inside_tmux"])
                    .env(CHILD, "1")
                    .env_remove("TMUX")
                    .env_remove("TMUX_PANE")
                    .env(key, value)
                    .status()
                    .unwrap();
                assert!(status.success(), "{key} placement check failed");
            }
            return;
        }
        assert_eq!(
            ProtocolSelection::Auto.resolve(),
            PetImageSupport::Unsupported(PetImageUnsupportedReason::RequiresVirtualPlacement)
        );
    }

    #[test]
    #[serial]
    fn explicit_protocol_still_resolves_inside_tmux() {
        let _guard = EnvVarGuard::new("TMUX", Some("session"));

        assert_eq!(
            ProtocolSelection::Kitty.resolve(),
            PetImageSupport::Supported(ImageProtocol::Kitty)
        );
        assert_eq!(
            ProtocolSelection::Sixel.resolve(),
            PetImageSupport::Supported(ImageProtocol::Sixel)
        );
    }

    #[test]
    fn sixel_frame_encodes_without_external_crate() {
        let dir = tempfile::tempdir().unwrap();
        let frame_path = dir.path().join("frame.png");
        let rgba = image::RgbaImage::from_pixel(1, 1, image::Rgba([255, 0, 0, 255]));
        rgba.save(&frame_path).unwrap();

        let sixel_path =
            sixel_frame(&frame_path, &dir.path().join("sixel"), /*height_px*/ 1).unwrap();
        let sixel = fs::read_to_string(sixel_path).unwrap();

        assert!(sixel.starts_with("\x1bP9;1;0q\"1;1;1;1"));
        assert!(sixel.contains("#224;2;100;0;0"));
        assert!(sixel.contains("#224@"));
        assert!(sixel.ends_with("\x1b\\"));
    }

    #[test]
    #[serial]
    fn kitty_file_png_transmission_encodes_local_file_reference() {
        let _guard = EnvVarGuard::new("TMUX", /*value*/ None);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("frame.png");
        fs::write(&path, b"png").unwrap();

        let command = kitty_transmit_png_file_with_id(
            &path,
            /*columns*/ 4,
            /*rows*/ 3,
            KittyPlacement::Cursor(7),
        )
        .unwrap();
        let path = path.canonicalize().unwrap();
        let payload = general_purpose::STANDARD.encode(path.to_string_lossy().as_bytes());

        assert_eq!(
            command,
            format!("\x1b_Ga=T,t=f,f=100,c=4,r=3,q=2,i=7,C=1;{payload}\x1b\\")
        );
    }
}
