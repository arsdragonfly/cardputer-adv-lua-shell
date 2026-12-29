use ariel_os::{
    cell::StaticCell,
    log::{error, info},
};
use embedded_graphics::{
    mono_font::{MonoTextStyle},
    pixelcolor::Rgb565,
    prelude::*,
    text::{Baseline, Text},
};
use embedded_hal::digital::OutputPin;
use heapless::String;
use lcd_async::{Display, interface, models::Model, raw_framebuf::{RawBufferBackendMut, RawFrameBuf}};
use vte::*;
use crate::font::{FontFamily, font_lookup};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid<const COLS: usize, const ROWS: usize> {
    ch: [[u16; COLS]; ROWS],
    colors: [[u8; COLS]; ROWS],
    flags: [[u8; COLS]; ROWS],
}

struct OwnedLineFrameBuffer<const COLS: usize, const FONTW: usize, const FONTH: usize>([[[[u8; 2]; FONTW]; COLS]; FONTH]);

impl<const COLS: usize, const FONTW: usize, const FONTH: usize> RawBufferBackendMut for OwnedLineFrameBuffer<COLS, FONTW, FONTH> {
    fn as_mut_u8_slice(&mut self) -> &mut [u8] {
        self.0.as_flattened_mut().as_flattened_mut().as_flattened_mut()
    }

    fn as_u8_slice(&self) -> &[u8] {
        self.0.as_flattened().as_flattened().as_flattened()
    }

    fn u8_len(&self) -> usize {
        2 * FONTW * COLS * FONTH
    }
}

pub struct TestTerminal<const COLS: usize, const ROWS: usize, const FONTW: usize, const FONTH: usize> {
    grid: Grid<COLS, ROWS>,
    index: usize,
    nrows_visible: usize,
    line_frame_buffer: RawFrameBuf<Rgb565, OwnedLineFrameBuffer<COLS, FONTW, FONTH>>,
}

impl<const COLS: usize, const ROWS: usize, const FONTW: usize, const FONTH: usize> TestTerminal<COLS, ROWS, FONTW, FONTH> {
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
            index: 0,
            nrows_visible,
            line_frame_buffer,
        }
    }

    pub async fn render<DI, MODEL, RST>(&mut self, display: &mut Display<DI, MODEL, RST>)
    where
        DI: interface::Interface<Word = u8>,
        MODEL: Model,
        RST: OutputPin,
    {
        let style = MonoTextStyle::new(Self::FONT_FAMILY.regular, Rgb565::WHITE);
        for i in 0..self.nrows_visible {
            let i = i % ROWS;
            self.line_frame_buffer.clear(Rgb565::BLACK);
            // remap to avoid NUL displaying as ?
            let mut remapped: [u16; COLS] = [0; COLS];
            for j in 0..COLS {
                let c = self.grid.ch[i][j];
                remapped[j] = if c == 0 { ' ' as u16 } else { c };
                let s = heapless::String::<4>::from_utf16(&remapped[j..j+1]).unwrap();
                Text::with_baseline(s.as_str(), Point::new((j * FONTW) as i32, 0), style, Baseline::Top)
                    .draw(&mut self.line_frame_buffer)
                    .unwrap();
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
        }
    }
}

impl<const COLS: usize, const ROWS: usize, const FONTW: usize, const FONTH: usize> Perform for TestTerminal<COLS, ROWS, FONTW, FONTH> {
    fn print(&mut self, c: char) {
        self.grid.ch[self.index / COLS][self.index % COLS] = u16::try_from(c).unwrap_or(char::REPLACEMENT_CHARACTER as u16);
        self.index += 1;
        if self.index >= COLS * ROWS {
            self.index -= COLS * ROWS
        }
    }

    fn execute(&mut self, _byte: u8) {}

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
