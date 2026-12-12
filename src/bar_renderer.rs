use crate::config::{
    BATTERY_SLOT_MAX_WIDTH, BUFFER_HEIGHT, BUFFER_WIDTH, CENTER_GAP, COLOR_BAT, COLOR_DATE,
    COLOR_TIME, COLOR_WS_FOCUSED, COLOR_WS_OPEN, PADDING,
};
use crate::font::{FontAtlas, GlyphId};
use crate::hyprland::Workspaces;
use crate::system::{Battery, Clock, Date};

pub struct BarState {
    pub workspaces: Workspaces,
    pub clock: Clock,
    pub date: Date,
    pub battery: Option<Battery>,
}

pub struct BarRenderer {
    atlas: FontAtlas,
    cached_ws: Option<Workspaces>,
    cached_ws_render_width: usize,
    cached_clock: Option<Clock>,
    cached_date: Option<Date>,
    cached_battery: Option<Battery>,
}

impl BarRenderer {
    pub fn new(atlas: FontAtlas) -> Self {
        Self {
            atlas,
            cached_ws: None,
            cached_ws_render_width: 0,
            cached_clock: None,
            cached_date: None,
            cached_battery: None,
        }
    }

    pub fn render_frame(
        &mut self,
        pixels: &mut [[u8; 4]],
        bar: &BarState,
        force_redraw: bool,
        mut damage_fn: impl FnMut(usize, usize),
    ) -> bool {
        let ws_changed = force_redraw || self.cached_ws != Some(bar.workspaces);
        let clock_changed = force_redraw || self.cached_clock != Some(bar.clock);
        let date_changed = force_redraw || self.cached_date != Some(bar.date);
        let bat_changed =
            bar.battery.is_some() && (force_redraw || self.cached_battery != bar.battery);

        if !ws_changed && !clock_changed && !date_changed && !bat_changed {
            return false;
        }

        if ws_changed {
            self.draw_workspaces(pixels, bar.workspaces, &mut damage_fn);
        }
        if date_changed {
            self.draw_date(pixels, bar.date, &mut damage_fn);
        }
        if clock_changed {
            self.draw_clock(pixels, bar.clock, &mut damage_fn);
        }
        if let Some(bat) = bar.battery
            && bat_changed
        {
            self.draw_battery(pixels, bat, &mut damage_fn);
        }

        true
    }

    fn clear_rect(pixels: &mut [[u8; 4]], x: usize, width: usize) {
        if x >= BUFFER_WIDTH || width == 0 {
            return;
        }
        let actual_w = width.min(BUFFER_WIDTH - x);
        for row in pixels
            .as_chunks_mut::<BUFFER_WIDTH>()
            .0
            .iter_mut()
            .take(BUFFER_HEIGHT)
        {
            row[x..x + actual_w].fill([0; 4]);
        }
    }

    fn draw_workspaces(
        &mut self,
        pixels: &mut [[u8; 4]],
        ws: Workspaces,
        damage_fn: &mut impl FnMut(usize, usize),
    ) {
        let mut total_width = PADDING;
        let mut visible_mask = 0u16;

        for num in 1..=10 {
            if (ws.occupied & (1 << (num - 1))) != 0 || ws.active == num as u8 {
                visible_mask |= 1 << (num - 1);
                let (digits, len) = FontAtlas::format_num(num, 1);
                total_width += self.atlas.measure_formatted_digits(&digits, len, 1) + PADDING;
            }
        }

        let clear_w = self.cached_ws_render_width.max(total_width);
        self.cached_ws = Some(ws);
        self.cached_ws_render_width = total_width;

        Self::clear_rect(pixels, 0, clear_w);
        damage_fn(0, clear_w);

        let mut x = PADDING;
        for num in 1..=10 {
            if (visible_mask & (1 << (num - 1))) != 0 {
                let color = if ws.active == num as u8 {
                    COLOR_WS_FOCUSED
                } else {
                    COLOR_WS_OPEN
                };
                let (digits, len) = FontAtlas::format_num(num, 1);
                self.atlas
                    .draw_formatted_digits(pixels, &mut x, &digits, len, color, 1);
                x += PADDING;
            }
        }
    }

    fn draw_date(
        &mut self,
        pixels: &mut [[u8; 4]],
        date: Date,
        damage_fn: &mut impl FnMut(usize, usize),
    ) {
        let center = BUFFER_WIDTH / 2;
        let max_width = self.atlas.date_slot_max_width;
        let slot_x = center
            .saturating_sub(CENTER_GAP / 2)
            .saturating_sub(max_width);
        Self::clear_rect(pixels, slot_x, max_width);
        damage_fn(slot_x, max_width);

        let (day_d, day_l) = FontAtlas::format_num(date.day as usize, 2);
        let (mon_d, mon_l) = FontAtlas::format_num(date.month as usize, 2);
        let (yr_d, yr_l) = FontAtlas::format_num(date.year as usize, 2);

        let slash_w = self.atlas.get_metrics(GlyphId::Slash).width;
        let content_width = self.atlas.measure_formatted_digits(&day_d, day_l, 1)
            + 1
            + slash_w
            + 1
            + self.atlas.measure_formatted_digits(&mon_d, mon_l, 1)
            + 1
            + slash_w
            + 1
            + self.atlas.measure_formatted_digits(&yr_d, yr_l, 0);

        let mut x = center
            .saturating_sub(CENTER_GAP / 2)
            .saturating_sub(content_width);

        self.atlas
            .draw_formatted_digits(pixels, &mut x, &day_d, day_l, COLOR_DATE, 1);
        x += 1;
        self.atlas
            .draw_centered_glyph(pixels, &mut x, GlyphId::Slash, COLOR_DATE, 1);
        self.atlas
            .draw_formatted_digits(pixels, &mut x, &mon_d, mon_l, COLOR_DATE, 1);
        x += 1;
        self.atlas
            .draw_centered_glyph(pixels, &mut x, GlyphId::Slash, COLOR_DATE, 1);
        self.atlas
            .draw_formatted_digits(pixels, &mut x, &yr_d, yr_l, COLOR_DATE, 0);

        self.cached_date = Some(date);
    }

    fn draw_clock(
        &mut self,
        pixels: &mut [[u8; 4]],
        clock: Clock,
        damage_fn: &mut impl FnMut(usize, usize),
    ) {
        let max_width = self.atlas.clock_slot_max_width;
        let slot_x = (BUFFER_WIDTH / 2) + (CENTER_GAP / 2);
        Self::clear_rect(pixels, slot_x, max_width);
        damage_fn(slot_x, max_width);

        let hour = clock.hour as usize;
        let hour_12 = match hour {
            0 => 12,
            13..=23 => hour - 12,
            _ => hour,
        };

        let (h_d, h_l) = FontAtlas::format_num(hour_12, 2);
        let (m_d, m_l) = FontAtlas::format_num(clock.minute as usize, 2);
        let mut x = slot_x;

        self.atlas
            .draw_formatted_digits(pixels, &mut x, &h_d, h_l, COLOR_TIME, 1);
        x += 1;
        self.atlas
            .draw_centered_glyph(pixels, &mut x, GlyphId::Colon, COLOR_TIME, 1);
        self.atlas
            .draw_formatted_digits(pixels, &mut x, &m_d, m_l, COLOR_TIME, 1);
        x += 1 + self.atlas.get_metrics(GlyphId::Space).width + 1;

        let ampm = if hour >= 12 { GlyphId::Pm } else { GlyphId::Am };
        self.atlas
            .draw_centered_glyph(pixels, &mut x, ampm, COLOR_TIME, 0);

        self.cached_clock = Some(clock);
    }

    fn draw_battery(
        &mut self,
        pixels: &mut [[u8; 4]],
        bat: Battery,
        damage_fn: &mut impl FnMut(usize, usize),
    ) {
        let slot_x = BUFFER_WIDTH.saturating_sub(BATTERY_SLOT_MAX_WIDTH);
        Self::clear_rect(pixels, slot_x, BATTERY_SLOT_MAX_WIDTH);
        damage_fn(slot_x, BATTERY_SLOT_MAX_WIDTH);

        if bat.state == 3 {
            let full_w = self.atlas.get_metrics(GlyphId::Full).width;
            let mut x = BUFFER_WIDTH.saturating_sub(PADDING + full_w);
            self.atlas
                .draw_centered_glyph(pixels, &mut x, GlyphId::Full, COLOR_BAT, 0);
        } else {
            let (pct_d, pct_l) = FontAtlas::format_num(bat.percent as usize, 1);
            let (h_d, h_l) = FontAtlas::format_num((bat.estimate_m / 60) as usize, 2);
            let (m_d, m_l) = FontAtlas::format_num((bat.estimate_m % 60) as usize, 2);

            let status_id = if bat.state == 2 {
                GlyphId::Plus
            } else {
                GlyphId::Minus
            };
            let pct_w = self.atlas.get_metrics(GlyphId::Percent).width;
            let status_w = self.atlas.get_metrics(status_id).width;
            let colon_w = self.atlas.get_metrics(GlyphId::Colon).width;

            let content_width = self.atlas.measure_formatted_digits(&pct_d, pct_l, 1)
                + 1
                + pct_w
                + 3
                + status_w
                + 3
                + self.atlas.measure_formatted_digits(&h_d, h_l, 1)
                + 1
                + colon_w
                + 1
                + self.atlas.measure_formatted_digits(&m_d, m_l, 0);

            let mut x = BUFFER_WIDTH.saturating_sub(PADDING + content_width);

            self.atlas
                .draw_formatted_digits(pixels, &mut x, &pct_d, pct_l, COLOR_BAT, 1);
            x += 1;
            self.atlas
                .draw_centered_glyph(pixels, &mut x, GlyphId::Percent, COLOR_BAT, 3);
            self.atlas
                .draw_centered_glyph(pixels, &mut x, status_id, COLOR_BAT, 3);
            self.atlas
                .draw_formatted_digits(pixels, &mut x, &h_d, h_l, COLOR_BAT, 1);
            x += 1;
            self.atlas
                .draw_centered_glyph(pixels, &mut x, GlyphId::Colon, COLOR_BAT, 1);
            self.atlas
                .draw_formatted_digits(pixels, &mut x, &m_d, m_l, COLOR_BAT, 0);
        }

        self.cached_battery = Some(bat);
    }
}
