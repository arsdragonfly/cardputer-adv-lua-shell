use crate::font::{FontFamily, font_lookup};
use ariel_os::{
    cell::StaticCell,
    log::{error, info},
};
use embedded_graphics::{
    mono_font::MonoTextStyle,
    pixelcolor::Rgb565,
    prelude::*,
    text::{Baseline, Text},
};
use embedded_hal::digital::OutputPin;
use heapless::String;
use lcd_async::{
    Display, interface,
    models::Model,
    raw_framebuf::{RawBufferBackendMut, RawFrameBuf},
};
use vte::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid<const COLS: usize, const ROWS: usize> {
    ch: [[u16; COLS]; ROWS],
    colors: [[u8; COLS]; ROWS],
    flags: [[u8; COLS]; ROWS],
}

struct OwnedLineFrameBuffer<const COLS: usize, const FONTW: usize, const FONTH: usize>(
    [[[[u8; 2]; FONTW]; COLS]; FONTH],
);

impl<const COLS: usize, const FONTW: usize, const FONTH: usize> RawBufferBackendMut
    for OwnedLineFrameBuffer<COLS, FONTW, FONTH>
{
    fn as_mut_u8_slice(&mut self) -> &mut [u8] {
        self.0
            .as_flattened_mut()
            .as_flattened_mut()
            .as_flattened_mut()
    }

    fn as_u8_slice(&self) -> &[u8] {
        self.0.as_flattened().as_flattened().as_flattened()
    }

    fn u8_len(&self) -> usize {
        2 * FONTW * COLS * FONTH
    }
}

pub struct TestTerminal<
    const COLS: usize,
    const ROWS: usize,
    const FONTW: usize,
    const FONTH: usize,
> {
    grid: Grid<COLS, ROWS>,
    nrows_visible: usize,
    row_view_begin: usize,
    row_last_content: usize,
    row_render_begin: usize,
    in_scrollback_state: bool,
    cursor_x: usize,
    cursor_y: usize,
    line_frame_buffer: RawFrameBuf<Rgb565, OwnedLineFrameBuffer<COLS, FONTW, FONTH>>,
}

impl<const COLS: usize, const ROWS: usize, const FONTW: usize, const FONTH: usize>
    TestTerminal<COLS, ROWS, FONTW, FONTH>
{
    const FONT_FAMILY: FontFamily = font_lookup(FONTW, FONTH).unwrap();
    pub fn new(nrows_visible: usize) -> TestTerminal<COLS, ROWS, FONTW, FONTH> {
        let line_frame_buffer = OwnedLineFrameBuffer([[[[0; 2]; FONTW]; COLS]; FONTH]);
        let line_frame_buffer = RawFrameBuf::new(line_frame_buffer, COLS * FONTW, FONTH);
        TestTerminal {
            grid: Grid {
                ch: [[0; COLS]; ROWS],
                colors: [[0; COLS]; ROWS],
                flags: [[0; COLS]; ROWS],
            },
            nrows_visible,
            row_view_begin: 0,
            row_last_content: 0,
            row_render_begin: 0,
            in_scrollback_state: false,
            cursor_x: 0,
            cursor_y: 0,
            line_frame_buffer,
        }
    }

    fn next_row(&self, row: usize) -> usize {
        (row + 1).rem_euclid(ROWS)
    }

    fn clear_row(&mut self, row: usize) {
        let row = row.rem_euclid(ROWS);
        self.grid.ch[row].fill(0);
        self.grid.colors[row].fill(0);
        self.grid.flags[row].fill(0);
    }

    fn set_view_begin(&mut self, row: usize) {
        self.row_view_begin = self.next_row(self.row_view_begin);
        if !self.in_scrollback_state {
            self.row_render_begin = self.row_view_begin;
        }
    }

    fn advance_row(&mut self) {
        if (self.row_last_content as isize - self.row_view_begin as isize)
            .rem_euclid(self.nrows_visible as isize) as usize
            + 1
            == self.nrows_visible
        {
            self.set_view_begin(self.next_row(self.row_view_begin));
        }
        self.row_last_content = self.next_row(self.row_last_content);
        self.clear_row(self.row_last_content);
    }

    pub async fn render<DI, MODEL, RST>(&mut self, display: &mut Display<DI, MODEL, RST>)
    where
        DI: interface::Interface<Word = u8>,
        MODEL: Model,
        RST: OutputPin,
    {
        let style = MonoTextStyle::new(Self::FONT_FAMILY.regular, Rgb565::WHITE);
        let mut beyond_content_end = false;
        for i in 0..self.nrows_visible {
            let index = (self.row_render_begin + i).rem_euclid(ROWS);
            self.line_frame_buffer.clear(Rgb565::BLACK);
            if !beyond_content_end {
                // remap to avoid NUL displaying as ?
                let mut remapped: [u16; COLS] = [0; COLS];
                for j in 0..COLS {
                    let c = self.grid.ch[index][j];
                    remapped[j] = if c == 0 { ' ' as u16 } else { c };
                    let s = heapless::String::<4>::from_utf16(&remapped[j..j + 1]).unwrap();
                    Text::with_baseline(
                        s.as_str(),
                        Point::new((j * FONTW) as i32, 0),
                        style,
                        Baseline::Top,
                    )
                    .draw(&mut self.line_frame_buffer)
                    .unwrap();
                }
            }
            display
                .show_raw_data(
                    0,
                    (i * FONTH) as u16,
                    (COLS * FONTW) as u16,
                    FONTH as u16,
                    self.line_frame_buffer.as_bytes(),
                )
                .await
                .unwrap();
            if index == self.row_last_content {
                beyond_content_end = true;
            }
        }
    }
}

impl<const COLS: usize, const ROWS: usize, const FONTW: usize, const FONTH: usize> Perform
    for TestTerminal<COLS, ROWS, FONTW, FONTH>
{
    fn print(&mut self, c: char) {
        let i = (self.row_view_begin + self.cursor_x).rem_euclid(ROWS);
        self.grid.ch[i][self.cursor_y] =
            u16::try_from(c).unwrap_or(char::REPLACEMENT_CHARACTER as u16);
        if self.cursor_y + 1 == COLS {
            self.advance_row();
            self.cursor_y = 0;
            self.cursor_x = (self.row_last_content as isize - self.row_view_begin as isize)
                .rem_euclid(self.nrows_visible as isize) as usize;
        } else {
            self.cursor_y += 1;
        }
    }

    fn execute(&mut self, byte: u8) {
        match byte {
            0x08 => {
                // BS
                self.cursor_y = self.cursor_y.saturating_sub(1);
            }
            0x0A => {
                // LF
                if (self.row_view_begin + self.cursor_x).rem_euclid(ROWS) == self.row_last_content {
                    self.advance_row();
                }
                if self.cursor_x + 1 != self.nrows_visible {
                    self.cursor_x += 1;
                }
            }
            0x0D => {
                // CR
                self.cursor_y = 0;
            }
            _ => {
                info!("Unhandled control byte: {:x}", byte);
            }
        }
    }

    fn hook(&mut self, _params: &Params, _intermediates: &[u8], _ignore: bool, _action: char) {}

    fn put(&mut self, _byte: u8) {}

    fn unhook(&mut self) {}

    fn osc_dispatch(&mut self, _params: &[&[u8]], _bell_terminated: bool) {}

    fn csi_dispatch(
        &mut self,
        _params: &Params,
        _intermediates: &[u8],
        _ignore: bool,
        _action: char,
    ) {
    }

    fn esc_dispatch(&mut self, _intermediates: &[u8], _ignore: bool, _byte: u8) {}

    fn terminated(&self) -> bool {
        false
    }
}
