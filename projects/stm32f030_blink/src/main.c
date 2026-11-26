/**
 * STM32F030R8 Nucleo-64 User LED Blink
 * Target: ARM Cortex-M0 (thumbv6m-none-eabi)
 * Flash: 64 KB at 0x08000000 | RAM: 8 KB at 0x20000000
 *
 * Hardware connections:
 * - Nucleo User LED (LD2): PA5 (Active HIGH: HIGH = ON, LOW = OFF)
 *
 * Timing constants:
 * - LED_ON_MS  = 5000 (5 seconds ON)
 * - LED_OFF_MS = 2000 (2 seconds OFF)
 */

#include <stdint.h>
#include <stdbool.h>

#define LED_ON_MS   5000
#define LED_OFF_MS  2000

/* STM32F030 RCC & GPIOA Peripheral Registers */
#define RCC_BASE            0x40021000UL
#define RCC_AHBENR          (*(volatile uint32_t *)(RCC_BASE + 0x14))
#define RCC_AHBENR_IOPAEN   (1UL << 17)

#define GPIOA_BASE          0x48000000UL
#define GPIOA_MODER         (*(volatile uint32_t *)(GPIOA_BASE + 0x00))
#define GPIOA_BSRR          (*(volatile uint32_t *)(GPIOA_BASE + 0x18))

/* Delay calibrated for 8 MHz default HSI clock (approx 4 cycles per loop iteration) */
static void delay_ms(volatile uint32_t ms) {
    while (ms > 0) {
        volatile uint32_t count = 2000;
        while (count > 0) {
            __asm__ volatile ("nop");
            count--;
        }
        ms--;
    }
}

static void init_led(void) {
    /* 1. Enable GPIOA peripheral clock on AHB */
    RCC_AHBENR |= RCC_AHBENR_IOPAEN;

    /* 2. Configure PA5 as general-purpose output (MODER5[1:0] = 01b) */
    GPIOA_MODER &= ~(0x3UL << (5 * 2));
    GPIOA_MODER |=  (0x1UL << (5 * 2));
}

static inline void led_on(void) {
    GPIOA_BSRR = (1UL << 5);         /* Bit 5 sets PA5 HIGH (LD2 ON) */
}

static inline void led_off(void) {
    GPIOA_BSRR = (1UL << (5 + 16));   /* Bit 21 resets PA5 LOW (LD2 OFF) */
}

int main(void) {
    init_led();

    while (1) {
        led_on();
        delay_ms(LED_ON_MS);

        led_off();
        delay_ms(LED_OFF_MS);
    }

    return 0;
}
