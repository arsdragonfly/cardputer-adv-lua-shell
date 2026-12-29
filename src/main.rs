#![no_main]
#![no_std]

extern crate alloc;
use alloc::boxed::Box;
use core::fmt;

use ariel_os::{
    cell::StaticCell,
    gpio::{Input, Output, Pull},
    hal::{self},
    i2c::controller::I2cDevice,
    log::{error, info},
    spi::main::{Kilohertz, highest_freq_in},
    time::{Delay, Duration, Timer},
};
use ariel_os_boards::pins;
use embassy_sync::mutex::Mutex;
use tca8418_rs::{
    Tca8418,
    register::{KEYPAD_GPIO1_ADDRESS, KEYPAD_GPIO2_ADDRESS, KEYPAD_GPIO3_ADDRESS},
};

use embedded_graphics::{pixelcolor::Rgb565, prelude::*};
use lcd_async::{
    Builder, interface,
    models::ST7789,
    options::{ColorInversion, Orientation, Rotation},
    raw_framebuf::RawFrameBuf,
};

use crate::term::{
    TestTerminal,
};

use vte::{Params, Parser, Perform};

mod term;
mod font;

// ST7789V2 1.14" 240x135 LCD (uses SPI2 when `spi` feature is enabled).
// Note: `bl_and_rgb_pwr` (GPIO38) also enables power to the Stamp-S3A WS2812 RGB LED.
ariel_os::hal::define_peripherals!(DisplayPeripherals {
    bl_and_rgb_pwr: GPIO38,
    rst: GPIO33,
    rs: GPIO34,
    mosi: GPIO35,
    sck: GPIO36,
    cs: GPIO37,
});

// TCA8418RTWR 56-key I2C keyboard controller (address 0x34 on `i2c_internal`).
ariel_os::hal::define_peripherals!(KeyboardPeripherals { int: GPIO11 });

// microSD card slot (TF-015); SPI lines are shared with EXT Cap-Bus P3 (uses SPI3).
ariel_os::hal::define_peripherals!(SdSpiPeripherals {
    cs: GPIO12,
    mosi: GPIO14,
    miso: GPIO39,
    sck: GPIO40,
});

// ES8311 audio codec (address 0x18 on `i2c_internal`) + NS4150B amp + MEMS mic.
ariel_os::hal::define_peripherals!(AudioPeripherals {
    i2s: I2S0,
    sclk: GPIO41,
    dsdin: GPIO42,
    lrck: GPIO43,
    asdout: GPIO46,
});

// Stamp-S3A WS2812 RGB LED (power-gated by `DisplayPeripherals::bl_and_rgb_pwr`) and IR emitter.
ariel_os::hal::define_peripherals!(LedAndIrPeripherals {
    rmt: RMT,
    rgb_data: GPIO21,
    ir_tx: GPIO44,
});

// Battery voltage divider (100k / 100k from VBAT_IN).
ariel_os::hal::define_peripherals!(BatteryPeripherals {
    adc: ADC1,
    vbat_pin: GPIO10,
});

// EXT 2.54-14P Cap-Bus expansion header (P3) & FPC1 unshared pins
// (I2C is on `i2c_internal`; SPI MOSI/MISO/SCK are in `SdSpiPeripherals`).
ariel_os::hal::define_peripherals!(ExpansionPeripherals {
    cap_reset: GPIO3,
    cap_int: GPIO4,
    cap_cs: GPIO5,
    cap_busy: GPIO6,
    cap_uart_tx: GPIO13,
    cap_uart_rx: GPIO15,
    fpc_io1: GPIO7,
});

ariel_os::hal::group_peripherals!(Peripherals {
    button: pins::Button0,
    // Internal I2C bus (GPIO8 SDA / GPIO9 SCL): ES8311 (0x18), TCA8418 (0x34), BMI270 (0x69), Cap-Bus.
    i2c_internal: pins::I2c0,
    // Grove HY2.0-4P port (GPIO2 SDA / GPIO1 SCL).
    i2c_grove: pins::I2c1,
    display: DisplayPeripherals,
    keyboard: KeyboardPeripherals,
    sd_spi: SdSpiPeripherals,
    audio: AudioPeripherals,
    led_and_ir: LedAndIrPeripherals,
    battery: BatteryPeripherals,
    expansion: ExpansionPeripherals,
});

struct AnyErr(Box<dyn fmt::Debug>);

// Note: don't impl `Debug` for `AnyErr` itself, or this would
// conflict with core's `impl<T> From<T> for T`.
impl<E: fmt::Debug + 'static> From<E> for AnyErr {
    fn from(e: E) -> Self {
        Self(Box::new(e))
    }
}

#[ariel_os::task]
async fn keyboard_task(keyboard_peripherals: KeyboardPeripherals, i2c: pins::I2c0) {
    let Err(e) = run_keyboard(keyboard_peripherals, i2c).await;
    error!("keyboard_task failed: {:?}", ariel_os::log::Debug2Format(&e.0));
}
async fn run_keyboard(keyboard_peripherals: KeyboardPeripherals, i2c: pins::I2c0) -> Result<!, AnyErr> {
    info!(
        "Hello from cardputer-adv-lua-shell! Running on {}.",
        ariel_os::buildinfo::BOARD
    );
    let i2c_bus = i2c.build_with_config(hal::i2c::controller::Config::default());
    let i2c_bus = Mutex::new(i2c_bus);
    let keypad_i2c = I2cDevice::new(&i2c_bus);

    let mut write_buf = [0u8; 2];
    let mut write_read_buf = [0u8; 1];
    let mut read_buf = [0u8; 1];
    let mut keypad = Tca8418::new(
        keypad_i2c,
        &mut write_buf,
        &mut write_read_buf,
        &mut read_buf,
        None::<Output<'_>>,
        Delay,
    );
    keypad.init().await?;
    keypad
        .write_register_raw(KEYPAD_GPIO1_ADDRESS, 0x7F)
        .await?;
    keypad
        .write_register_raw(KEYPAD_GPIO2_ADDRESS, 0xFF)
        .await?;
    keypad
        .write_register_raw(KEYPAD_GPIO3_ADDRESS, 0x00)
        .await?;
    let mut int = Input::builder(keyboard_peripherals.int, Pull::Up)
        .build_with_interrupt()?;

    //drain after soft reset
    loop {
        let Ok(result) = keypad.poll_fifo().await else {
            error!("I2C communication error polling TCA8418 for events!");
            break;
        };

        // If there was no event then the FIFO is empty.
        let Some(_) = result else {
            break;
        };
        keypad.clear_all_interrupts().await?;
    }

    // Start a loop listening for interrupt events from the TCA8418 and logging them.
    loop {
        // Process the FIFO buffer in a loop until there are no events left.
        int.wait_for_low().await;
        loop {
            // Poll the FIFO for the key event currently at it's head.
            let Ok(result) = keypad.poll_fifo().await else {
                error!("I2C communication error polling TCA8418 for events!");
                break;
            };

            // If there was no event then the FIFO is empty.
            let Some(event) = result else {
                break;
            };

            // Otherwise, we can process the received event.
            let keycode = event.key_index();
            if event.key_pressed() {
                info!("Key {} pressed!", keycode);
            } else {
                info!("Key {} released!", keycode);
            }
        }

        info!("TCA8418 FIFO cleared!");

        keypad.clear_all_interrupts().await?;
    }
}

const WIDTH: usize = 240;
const HEIGHT: usize = 135;
const PIXEL_SIZE: usize = 2; // RGB565 = 2 bytes per pixel
const FRAME_SIZE: usize = WIDTH * HEIGHT * PIXEL_SIZE;

static FRAME_BUFFER: StaticCell<[u8; FRAME_SIZE]> = StaticCell::new();

#[ariel_os::task]
async fn lcd_task(peripherals: DisplayPeripherals) {
    let Err(e) = run_lcd(peripherals).await;
    error!("lcd_task failed: {:?}", ariel_os::log::Debug2Format(&e.0));
}

async fn run_lcd(peripherals: DisplayPeripherals) -> Result<!, AnyErr> {
    let mut config = hal::spi::main::Config::default();
    config.frequency = const { highest_freq_in(Kilohertz::kHz(0)..=Kilohertz::kHz(62_500)) };
    let spi_bus = hal::spi::main::SPI2::new(
        peripherals.sck,
        esp_hal::gpio::NoPin,
        peripherals.mosi,
        config,
    );
    let spi_bus: Mutex<embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex, _> =
        Mutex::new(spi_bus);
    let cs_output = ariel_os::gpio::Output::new(peripherals.cs, ariel_os::gpio::Level::High);
    let spi_device = ariel_os::spi::main::SpiDevice::new(&spi_bus, cs_output);
    let mut bl =
        ariel_os::gpio::Output::new(peripherals.bl_and_rgb_pwr, ariel_os::gpio::Level::Low);
    let rst = ariel_os::gpio::Output::new(peripherals.rst, ariel_os::gpio::Level::Low);
    let rs = ariel_os::gpio::Output::new(peripherals.rs, ariel_os::gpio::Level::Low);
    let di = interface::SpiInterface::new(spi_device, rs);
    let mut delay = ariel_os::reexports::embassy_time::Delay;
    let mut display = Builder::new(ST7789, di)
        .reset_pin(rst)
        .display_size(HEIGHT as u16, WIDTH as u16)
        .display_offset(52, 40)
        .orientation(Orientation {
            rotation: Rotation::Deg90,
            mirrored: false,
        })
        .invert_colors(ColorInversion::Inverted)
        .init(&mut delay)
        .await?;
    // Initialize frame buffer
    let frame_buffer = FRAME_BUFFER.init_with(|| [0; FRAME_SIZE]);
    // Create a framebuffer for drawing
    let mut raw_fb =
        RawFrameBuf::<Rgb565, _>::new(frame_buffer.as_mut_slice(), WIDTH, HEIGHT);
    // Clear the framebuffer to black
    raw_fb.clear(Rgb565::BLUE)?;
    display
        .show_raw_data(0, 0, WIDTH as u16, HEIGHT as u16, frame_buffer)
        .await?;
    bl.set_high();
    let mut term = TestTerminal::<40, 12, 6, 10>::new(12);
    let mut state_machine = Parser::new();
    state_machine.advance(&mut term, "Hello World!".as_bytes());
    let mut time: usize = 0;
    loop {
        state_machine.advance(&mut term, heapless::format!(20; "{}\x08\x0A", time).unwrap().as_bytes());
        term.render(&mut display).await;
        time += 1;
        Timer::after(Duration::from_millis(1000)).await;
    }
}

#[ariel_os::spawner(autostart, peripherals)]
fn main(spawner: ariel_os::asynch::Spawner, peripherals: Peripherals) {
    spawner.spawn(keyboard_task(peripherals.keyboard, peripherals.i2c_internal).unwrap());
    spawner.spawn(lcd_task(peripherals.display).unwrap());
}
