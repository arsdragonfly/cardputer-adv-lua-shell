use ariel_os::{
    cell::StaticCell,
    log::{error, info},
};
use embedded_graphics::{
    mono_font::{MonoTextStyle, ascii::FONT_6X10},
    pixelcolor::Rgb565,
    prelude::*,
    text::{Baseline, Text},
};
use embedded_hal::digital::OutputPin;
use heapless::String;
use lcd_async::{Display, interface, models::Model, raw_framebuf::RawFrameBuf};
use vte::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid<const N: usize> {
    ch: [u16; N],
    colors: [u8; N],
    flags: [u8; N],
}

pub const GRID_WIDTH: usize = 40;
pub const GRID_WIDTH_BYTES: usize = GRID_WIDTH * 2;
pub const GRID_HEIGHT: usize = 12;
pub const GRID_SIZE: usize = GRID_WIDTH * GRID_HEIGHT;

pub const FONT_WIDTH: usize = 6;
pub const FONT_HEIGHT: usize = 10;
pub const LINE_FRAME_SIZE: usize = GRID_WIDTH * FONT_WIDTH * FONT_HEIGHT * 2;

static LINE_FRAME_BUFFER: StaticCell<[u8; LINE_FRAME_SIZE]> = StaticCell::new();

pub struct TestTerminal<const N: usize> {
    grid: Grid<N>,
    index: usize,
    line_frame_buffer: RawFrameBuf<Rgb565, &'static mut [u8]>,
}

impl<const N: usize> TestTerminal<N> {
    pub fn new() -> TestTerminal<N> {
        let line_frame_buffer = LINE_FRAME_BUFFER.init_with(|| [0; LINE_FRAME_SIZE]);
        let line_frame_buffer = RawFrameBuf::new(
            line_frame_buffer.as_mut_slice(),
            GRID_WIDTH * FONT_WIDTH,
            FONT_HEIGHT,
        );
        TestTerminal {
            grid: Grid {
                ch: [0; N],
                colors: [0; N],
                flags: [0; N],
            },
            index: 0,
            line_frame_buffer,
        }
    }

    pub async fn render<DI, MODEL, RST>(&mut self, display: &mut Display<DI, MODEL, RST>)
    where
        DI: interface::Interface<Word = u8>,
        MODEL: Model,
        RST: OutputPin,
    {
        let style = MonoTextStyle::new(&FONT_6X10, Rgb565::WHITE);
        for i in 0..GRID_HEIGHT {
            self.line_frame_buffer.clear(Rgb565::BLACK);
            let mut remapped_slice: [u16; GRID_WIDTH] = [0; GRID_WIDTH];
            for j in 0..GRID_WIDTH {
                let c = self.grid.ch[i * GRID_WIDTH + j];
                remapped_slice[j] = if c == 0 { ' ' as u16 } else { c };
            }
            let s = String::<GRID_WIDTH_BYTES>::from_utf16(
                &remapped_slice,
            )
            .unwrap();
            info!("{} {}", i, s.as_str());
            Text::with_baseline(s.as_str(), Point::new(0, 0), style, Baseline::Top)
                .draw(&mut self.line_frame_buffer)
                .unwrap();
            display
                .show_raw_data(
                    0,
                    (i * FONT_HEIGHT) as u16,
                    (GRID_WIDTH * FONT_WIDTH) as u16,
                    FONT_HEIGHT as u16,
                    self.line_frame_buffer.as_bytes(),
                )
                .await
                .unwrap();
        }
    }
}

impl<const N: usize> Perform for TestTerminal<N> {
    fn print(&mut self, c: char) {
        self.grid.ch[self.index] = u16::try_from(c).unwrap_or(char::REPLACEMENT_CHARACTER as u16);
        self.index += 1;
        if self.index >= GRID_WIDTH * GRID_HEIGHT {
            self.index -= GRID_WIDTH * GRID_HEIGHT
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
