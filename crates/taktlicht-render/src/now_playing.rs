//! Horizon Baseline Strip: zero-overlap Now Playing bar rendered directly into `DrawList`.
//!
//! Pairs a 16x16 proportional Squircle Matrix cover-art grid with a 5x7 Squircle Dot-Matrix
//! character readout and a 1 px structural horizon progress hairline. All geometry uses pure
//! semantic `Palette` tokens on `#000000` OLED black and passes through `post.wgsl` uniformly
//! across OLED Pure, CRT, CRT + Phosphor, and VFD display emulations.

use crate::palette::Palette;
use crate::primitives::DrawList;

/// Side length of the downsampled luminance grid used for Squircle Matrix cover art.
pub const ARTWORK_GRID_SIZE: usize = 16;
/// Total luminance samples in `NowPlayingInfo::artwork_luma` (`16 * 16 = 256`).
pub const ARTWORK_LUMA_LEN: usize = ARTWORK_GRID_SIZE * ARTWORK_GRID_SIZE;

/// Snapshot of currently playing track metadata consumed by the Horizon Baseline Strip.
#[derive(Debug, Clone, PartialEq)]
pub struct NowPlayingInfo {
    pub title: String,
    pub artist: String,
    pub elapsed_secs: f32,
    pub duration_secs: f32,
    pub is_playing: bool,
    /// Optional 16x16 row-major grayscale luminance (`0..=255`) for Squircle Matrix cover art.
    pub artwork_luma: Option<[u8; ARTWORK_LUMA_LEN]>,
}

impl NowPlayingInfo {
    /// Returns `true` when there is at least a title or artist to display.
    pub fn has_text(&self) -> bool {
        !self.title.trim().is_empty() || !self.artist.trim().is_empty()
    }

    /// Normalized `(title, artist)` identity used to detect genuine track changes.
    pub fn identity(&self) -> (&str, &str) {
        (self.title.trim(), self.artist.trim())
    }
}

/// Computes the dedicated bottom strip height (in logical pixels) yielded by the visualizer.
pub fn strip_height(viewport_h: f32) -> f32 {
    if viewport_h < 120.0 {
        return 0.0;
    }
    (viewport_h * 0.10).clamp(44.0, 92.0)
}

/// Appends the Horizon Baseline Strip into `list` in the bottom `strip_h` pixels of `(w, h)`.
///
/// The visualizer should be rendered into `(w, h - strip_h)` beforehand so zero primitives
/// overlap across all 25 visualizers.
#[allow(clippy::too_many_arguments)]
pub fn draw_horizon_strip(
    list: &mut DrawList,
    info: &NowPlayingInfo,
    beat: f32,
    palette: &Palette,
    w: f32,
    h: f32,
    strip_h: f32,
    scroll_time: f32,
) {
    if w < 120.0 || h < 120.0 || strip_h < 24.0 || !info.has_text() {
        return;
    }

    let mx = (w * 0.022).max(12.0);
    let y_top = (h - strip_h).max(0.0);
    let span_w = (w - mx * 2.0).max(1.0);
    let beat_clamped = beat.clamp(0.0, 1.0);

    // 1 px structural horizon line — doubles as playback progress hairline
    list.rect(
        mx,
        y_top,
        span_w,
        1.2,
        0.0,
        Palette::with_alpha(palette.ink, 0.12),
    );
    if info.duration_secs > 0.5 {
        let progress = (info.elapsed_secs / info.duration_secs).clamp(0.0, 1.0);
        if progress > 0.001 {
            list.rect(
                mx,
                y_top,
                span_w * progress,
                1.6,
                0.0,
                Palette::with_alpha(palette.low, 0.85 + beat_clamped * 0.15),
            );
        }
    }

    let compact = w < h || w < 600.0;
    let cy = y_top + strip_h * 0.53;
    let mut text_left = mx;

    // Optional 16x16 proportional Squircle Matrix cover art flush with `mx`
    if let Some(grid) = &info.artwork_luma {
        let art_size = if compact {
            (strip_h * 0.58).floor().clamp(24.0, 48.0)
        } else {
            (strip_h * 0.66).floor().max(24.0)
        };
        let art_y = (cy - art_size * 0.5).round();
        draw_squircle_matrix_cover(list, grid, mx, art_y, art_size, palette);
        let art_gap = if compact {
            (art_size * 0.30).round()
        } else {
            (art_size * 0.42).round()
        };
        text_left = mx + art_size + art_gap;
    }

    // 5x7 Squircle Dot-Matrix sizing (smaller & two-line stacked on portrait/narrow viewports)
    let cell = if compact {
        (strip_h * 0.028).clamp(1.5, 2.25)
    } else {
        (strip_h * 0.042).clamp(1.6, 3.4)
    };
    let time_cell = if compact { cell * 0.86 } else { cell * 0.92 };
    let text_y = if compact { y_top + strip_h * 0.36 } else { cy };

    // Timecode: separate second line in portrait/compact mode so title gets the full strip width;
    // right-aligned inline on wide landscape/desktop viewports.
    let mut text_right = w - mx;
    if let Some(time_str) = format_timecode(info.elapsed_secs, info.duration_secs) {
        if compact {
            let time_y = y_top + strip_h * 0.72;
            draw_5x7_text(
                list,
                &time_str,
                text_left,
                time_y,
                time_cell,
                Palette::with_alpha(palette.ink, 0.48),
                Some((text_left, text_right)),
            );
        } else {
            let tw = measure_5x7(&time_str, time_cell);
            let time_x = (w - mx - tw).max(text_left + cell * 8.0);
            if time_x > text_left + cell * 12.0 {
                draw_5x7_text(
                    list,
                    &time_str,
                    time_x,
                    cy,
                    time_cell,
                    Palette::with_alpha(palette.ink, 0.48),
                    None,
                );
                text_right = time_x - cell * 6.0;
            }
        }
    }

    let avail_w = text_right - text_left;
    if avail_w <= cell * 6.0 {
        return;
    }

    let title = normalize_matrix_text(&info.title);
    let artist = normalize_matrix_text(&info.artist);

    let title_col = Palette::with_alpha(palette.ink, 0.92);
    let sep_col = Palette::with_alpha(palette.low, 0.55 + beat_clamped * 0.45);
    let artist_col = Palette::with_alpha(palette.ink, 0.46);

    let title_w = measure_5x7(&title, cell);
    let sep_gap = cell * 4.5;
    let sep_w = measure_5x7("·", cell);
    let artist_w = measure_5x7(&artist, cell);

    let total_w = if !title.is_empty() && !artist.is_empty() {
        title_w + sep_gap + sep_w + sep_gap + artist_w
    } else {
        title_w.max(artist_w)
    };

    // Gentle VFD marquee scroll only when the full text overflows the available span
    let scroll_x = if total_w > avail_w {
        let overflow = total_w - avail_w;
        let speed = cell * 18.0; // calm ~3 chars/sec hardware VFD scroll
        let travel_secs = (overflow / speed).max(1.0);
        let pause_start = 2.5_f32;
        let pause_end = 1.8_f32;
        let cycle = pause_start + travel_secs + pause_end;
        let phase = scroll_time.rem_euclid(cycle);
        if phase <= pause_start {
            0.0
        } else if phase >= pause_start + travel_secs {
            overflow
        } else {
            ((phase - pause_start) / travel_secs) * overflow
        }
    } else {
        0.0
    };

    let clip = Some((text_left, text_right));
    let mut cursor = text_left - scroll_x;

    if !title.is_empty() {
        draw_5x7_text(list, &title, cursor, text_y, cell, title_col, clip);
        cursor += title_w;
    }
    if !title.is_empty() && !artist.is_empty() {
        cursor += sep_gap;
        draw_5x7_text(list, "·", cursor, text_y, cell, sep_col, clip);
        cursor += sep_w + sep_gap;
    }
    if !artist.is_empty() {
        draw_5x7_text(list, &artist, cursor, text_y, cell, artist_col, clip);
    }
}

fn draw_squircle_matrix_cover(
    list: &mut DrawList,
    grid: &[u8; ARTWORK_LUMA_LEN],
    x0: f32,
    y0: f32,
    size: f32,
    palette: &Palette,
) {
    let cell = size / ARTWORK_GRID_SIZE as f32;
    for gy in 0..ARTWORK_GRID_SIZE {
        for gx in 0..ARTWORK_GRID_SIZE {
            let luma = grid[gy * ARTWORK_GRID_SIZE + gx] as f32 / 255.0;
            // Pure #000000 OLED discipline: omit dark/unlit cells completely
            if luma < 0.11 {
                continue;
            }
            let dot = (0.28 + luma * 0.62).min(0.84) * cell;
            let ox = x0 + gx as f32 * cell + (cell - dot) * 0.5;
            let oy = y0 + gy as f32 * cell + (cell - dot) * 0.5;
            let base = if luma > 0.76 {
                palette.ink
            } else if luma > 0.50 {
                palette.mid
            } else {
                palette.low
            };
            let alpha = (0.48 + luma * 0.52).clamp(0.0, 1.0);
            list.rect(
                ox,
                oy,
                dot,
                dot,
                dot * 0.32,
                Palette::with_alpha(base, alpha),
            );
        }
    }
}

fn format_timecode(elapsed_secs: f32, duration_secs: f32) -> Option<String> {
    if duration_secs > 0.5 {
        let e = elapsed_secs.max(0.0).min(duration_secs) as u32;
        let d = duration_secs as u32;
        Some(format!(
            "{:02}:{:02}/{:02}:{:02}",
            e / 60,
            e % 60,
            d / 60,
            d % 60
        ))
    } else if elapsed_secs > 0.5 {
        let e = elapsed_secs as u32;
        Some(format!("{:02}:{:02}", e / 60, e % 60))
    } else {
        None
    }
}

/// Normalizes Unicode track metadata into clean uppercase 5x7 matrix glyphs (folding common accents).
fn normalize_matrix_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.trim().chars() {
        let folded = match ch {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' => {
                'A'
            }
            'ç' | 'Ç' => 'C',
            'è' | 'é' | 'ê' | 'ë' | 'È' | 'É' | 'Ê' | 'Ë' => 'E',
            'ì' | 'í' | 'î' | 'ï' | 'Ì' | 'Í' | 'Î' | 'Ï' => 'I',
            'ñ' | 'Ñ' => 'N',
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' | 'Ø' => {
                'O'
            }
            'ù' | 'ú' | 'û' | 'ü' | 'Ù' | 'Ú' | 'Û' | 'Ü' => 'U',
            'ý' | 'ÿ' | 'Ý' | 'Ÿ' => 'Y',
            'ß' => {
                out.push_str("SS");
                continue;
            }
            '–' | '—' | '−' => '-',
            '’' | '‘' => '\'',
            '“' | '”' => '"',
            '•' | '·' => '·',
            other => other.to_ascii_uppercase(),
        };
        if glyph_5x7(folded).is_some() {
            out.push(folded);
        } else if folded.is_whitespace() {
            out.push(' ');
        }
    }
    out
}

fn measure_5x7(text: &str, cell: f32) -> f32 {
    let count = text.chars().count();
    if count == 0 {
        0.0
    } else {
        count as f32 * (cell * 6.2) - cell * 1.2
    }
}

fn draw_5x7_text(
    list: &mut DrawList,
    text: &str,
    x: f32,
    cy: f32,
    cell: f32,
    color: [f32; 4],
    clip_x: Option<(f32, f32)>,
) {
    let total_h = cell * 7.0;
    let y0 = cy - total_h * 0.5;
    let pitch = cell * 6.2;
    let dot = cell * 0.78;
    let pad = (cell - dot) * 0.5;
    let radius = dot * 0.36;

    for (idx, ch) in text.chars().enumerate() {
        let gx = x + idx as f32 * pitch;
        if let Some((min_x, max_x)) = clip_x
            && (gx + cell * 5.0 < min_x || gx > max_x)
        {
            continue;
        }
        let Some(rows) = glyph_5x7(ch) else {
            continue;
        };
        for (r, &bits) in rows.iter().enumerate() {
            if bits == 0 {
                continue;
            }
            let py = y0 + r as f32 * cell + pad;
            for c in 0..5 {
                if (bits & (1 << (4 - c))) != 0 {
                    let px = gx + c as f32 * cell + pad;
                    if let Some((min_x, max_x)) = clip_x
                        && (px < min_x || px + dot > max_x)
                    {
                        continue;
                    }
                    list.rect(px, py, dot, dot, radius, color);
                }
            }
        }
    }
}

/// 5x7 hardware dot-matrix glyph table (7 rows x 5 bits, MSB = left column).
const fn glyph_5x7(ch: char) -> Option<[u8; 7]> {
    Some(match ch {
        'A' => [
            0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        'B' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110,
        ],
        'C' => [
            0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110,
        ],
        'D' => [
            0b11100, 0b10010, 0b10001, 0b10001, 0b10001, 0b10010, 0b11100,
        ],
        'E' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111,
        ],
        'F' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
        'G' => [
            0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01111,
        ],
        'H' => [
            0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        'I' => [
            0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        'J' => [
            0b00111, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100,
        ],
        'K' => [
            0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001,
        ],
        'L' => [
            0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111,
        ],
        'M' => [
            0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001,
        ],
        'N' => [
            0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001,
        ],
        'O' => [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        'P' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
        'Q' => [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101,
        ],
        'R' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001,
        ],
        'S' => [
            0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        'T' => [
            0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        'U' => [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        'V' => [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100,
        ],
        'W' => [
            0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001,
        ],
        'X' => [
            0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001,
        ],
        'Y' => [
            0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        'Z' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111,
        ],
        '0' => [
            0b01110, 0b10011, 0b10101, 0b10101, 0b11001, 0b10001, 0b01110,
        ],
        '1' => [
            0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        '2' => [
            0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111,
        ],
        '3' => [
            0b01110, 0b10001, 0b00001, 0b00110, 0b00001, 0b10001, 0b01110,
        ],
        '4' => [
            0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010,
        ],
        '5' => [
            0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110,
        ],
        '6' => [
            0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110,
        ],
        '7' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000,
        ],
        '8' => [
            0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110,
        ],
        '9' => [
            0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100,
        ],
        ':' => [
            0b00000, 0b00100, 0b00100, 0b00000, 0b00100, 0b00100, 0b00000,
        ],
        '/' => [
            0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000,
        ],
        '-' => [
            0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000,
        ],
        '+' => [
            0b00000, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0b00000,
        ],
        '.' => [
            0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00100, 0b00100,
        ],
        ',' => [
            0b00000, 0b00000, 0b00000, 0b00000, 0b00100, 0b00100, 0b01000,
        ],
        '·' => [
            0b00000, 0b00000, 0b00000, 0b00100, 0b00000, 0b00000, 0b00000,
        ],
        '\'' => [
            0b00100, 0b00100, 0b01000, 0b00000, 0b00000, 0b00000, 0b00000,
        ],
        '"' => [
            0b01010, 0b01010, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000,
        ],
        '&' => [
            0b01100, 0b10010, 0b10100, 0b01000, 0b10101, 0b10010, 0b01101,
        ],
        '(' => [
            0b00010, 0b00100, 0b01000, 0b01000, 0b01000, 0b00100, 0b00010,
        ],
        ')' => [
            0b01000, 0b00100, 0b00010, 0b00010, 0b00010, 0b00100, 0b01000,
        ],
        '!' => [
            0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00000, 0b00100,
        ],
        '?' => [
            0b01110, 0b10001, 0b00001, 0b00110, 0b00100, 0b00000, 0b00100,
        ],
        '#' => [
            0b01010, 0b01010, 0b11111, 0b01010, 0b11111, 0b01010, 0b01010,
        ],
        '_' => [
            0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b11111,
        ],
        ' ' => [0b00000; 7],
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PaletteId;

    #[test]
    fn horizon_strip_emits_finite_primitives_inside_bottom_band() {
        let mut grid = [0u8; ARTWORK_LUMA_LEN];
        for (i, px) in grid.iter_mut().enumerate() {
            *px = ((i * 7) % 256) as u8;
        }
        let info = NowPlayingInfo {
            title: "Dayvan Cowboy".into(),
            artist: "Boards of Canada".into(),
            elapsed_secs: 82.0,
            duration_secs: 300.0,
            is_playing: true,
            artwork_luma: Some(grid),
        };
        let w = 1280.0;
        let h = 800.0;
        let sh = strip_height(h);
        assert!((44.0..=92.0).contains(&sh));

        for pal_id in PaletteId::ALL {
            let mut list = DrawList::with_capacity(512);
            draw_horizon_strip(&mut list, &info, 0.7, &pal_id.palette(), w, h, sh, 0.0);
            assert!(!list.is_empty());
            for p in list.instances() {
                assert!(p.p0[0].is_finite() && p.p0[1].is_finite());
                assert!(p.p1[0].is_finite() && p.p1[1].is_finite());
                assert!(
                    p.p0[1] - p.p1[1] >= h - sh - 0.5,
                    "strip primitive leaked above horizon: y={} < {}",
                    p.p0[1] - p.p1[1],
                    h - sh
                );
            }
        }
    }

    #[test]
    fn pitch_black_artwork_emits_zero_cover_cells() {
        let info = NowPlayingInfo {
            title: "A".into(),
            artist: String::new(),
            elapsed_secs: 0.0,
            duration_secs: 0.0,
            is_playing: true,
            artwork_luma: Some([0u8; ARTWORK_LUMA_LEN]),
        };
        let mut with_black_art = DrawList::with_capacity(64);
        draw_horizon_strip(
            &mut with_black_art,
            &info,
            0.0,
            &PaletteId::StudioGreen.palette(),
            1280.0,
            800.0,
            80.0,
            0.0,
        );

        let info_no_art = NowPlayingInfo {
            artwork_luma: None,
            ..info
        };
        let mut without_art = DrawList::with_capacity(64);
        draw_horizon_strip(
            &mut without_art,
            &info_no_art,
            0.0,
            &PaletteId::StudioGreen.palette(),
            1280.0,
            800.0,
            80.0,
            0.0,
        );

        assert_eq!(
            with_black_art.len(),
            without_art.len(),
            "all-black cover matrix must emit zero lit cells"
        );
    }

    #[test]
    fn unicode_diacritics_fold_cleanly_for_5x7_matrix() {
        assert_eq!(normalize_matrix_text("Röyksopp — Éple"), "ROYKSOPP - EPLE");
        assert_eq!(normalize_matrix_text("Straße"), "STRASSE");
    }
}
