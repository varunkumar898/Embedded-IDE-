//! STM32F103C8 (Blue Pill) Rust Firmware
//!
//! Target: thumbv7m-none-eabi (Cortex-M3, no FPU)
//! Flash: 64 KB at 0x08000000 | RAM: 20 KB at 0x20000000
//!
//! Hardware connections:
//! - Onboard LED: PC13 (Active LOW)
//! - USART1 TX: PA9 (115200 8N1)
//! - USART1 RX: PA10 (115200 8N1)

#![no_std]
#![no_main]

use cortex_m_rt::entry;
use panic_halt as _;
use stm32f1xx_hal::{
    pac,
    prelude::*,
    serial::{Config, Serial},
};

#[entry]
fn main() -> ! {
    // Take ownership of core and device peripherals
    let cp = cortex_m::Peripherals::take().unwrap();
    let dp = pac::Peripherals::take().unwrap();

    // Set up flash and clocks
    let mut flash = dp.FLASH.constrain();
    let rcc = dp.RCC.constrain();
    let clocks = rcc.cfgr.use_hse(8.MHz()).sysclk(72.MHz()).pclk1(36.MHz()).freeze(&mut flash.acr);

    // Set up GPIO ports
    let mut gpioc = dp.GPIOC.split();
    let mut gpioa = dp.GPIOA.split();

    // Configure PC13 as push-pull output for LED (Active LOW)
    let mut led = gpioc.pc13.into_push_pull_output(&mut gpioc.crh);
    led.set_high(); // LED OFF initially

    // Configure USART1: PA9 (TX), PA10 (RX)
    let tx = gpioa.pa9.into_alternate_push_pull(&mut gpioa.crh);
    let rx = gpioa.pa10;
    let mut serial = Serial::new(
        dp.USART1,
        (tx, rx),
        &mut dp.AFIO.mapr,
        Config::default().baudrate(115200.bps()),
        &clocks,
    );

    // Initial message
    let msg = b"STM32F103C8 Blue Pill Rust Firmware Initialized\r\n";
    for &b in msg {
        nb::block!(serial.tx.write(b)).ok();
    }

    let mut delay = cp.SYST.delay(&clocks);

    loop {
        // Toggle LED: Active LOW (LOW = ON, HIGH = OFF)
        led.set_low();
        delay.delay_ms(500_u32);

        led.set_high();
        delay.delay_ms(500_u32);

        // Send 1 Hz heartbeat message
        let hello = b"HELLO\r\n";
        for &b in hello {
            nb::block!(serial.tx.write(b)).ok();
        }
    }
}
