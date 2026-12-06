/*
 * STM32F401RE Embedded IDE Firmware
 * Target: STM32F401RE (ARM Cortex-M4 @ 16 MHz HSI)
 *
 * Hardware: Nucleo-F401RE user LED LD2 on PA5 (active HIGH).
 *
 * This project is intentionally dependency-free: it uses only the Cortex-M4
 * core peripherals and the STM32F4 RCC/GPIO registers, so it builds and runs
 * without an external HAL package.
 */

#include <stdint.h>

#define RCC_BASE        0x40023800UL
#define RCC_AHB1ENR     (*(volatile uint32_t *)(RCC_BASE + 0x30))
#define RCC_AHB1ENR_GPIOAEN (1UL << 0)

#define GPIOA_BASE      0x40020000UL
#define GPIOA_MODER     (*(volatile uint32_t *)(GPIOA_BASE + 0x00))
#define GPIOA_BSRR      (*(volatile uint32_t *)(GPIOA_BASE + 0x18))

#define SYST_CSR        (*(volatile uint32_t *)0xE000E010UL)
#define SYST_RVR        (*(volatile uint32_t *)0xE000E014UL)
#define SYST_CVR        (*(volatile uint32_t *)0xE000E018UL)

#define SYST_CSR_ENABLE     (1UL << 0)
#define SYST_CSR_CLKSOURCE  (1UL << 2)
#define SYST_CSR_COUNTFLAG  (1UL << 16)

/* The reset clock is the 16 MHz HSI. */
#define SYSTICK_TICKS_PER_MS 16000UL

static void delay_ms(uint32_t milliseconds)
{
    SYST_RVR = SYSTICK_TICKS_PER_MS - 1UL;
    SYST_CVR = 0;
    SYST_CSR = SYST_CSR_CLKSOURCE | SYST_CSR_ENABLE;

    for (uint32_t elapsed = 0; elapsed < milliseconds; elapsed++) {
        SYST_CVR = 0;
        while ((SYST_CSR & SYST_CSR_COUNTFLAG) == 0) {
            /* Poll the SysTick COUNTFLAG; interrupts stay disabled. */
        }
    }

    SYST_CSR = 0;
}

static void init_led(void)
{
    RCC_AHB1ENR |= RCC_AHB1ENR_GPIOAEN;

    /* PA5: general-purpose output, push-pull, low speed. */
    GPIOA_MODER &= ~(0x3UL << (5 * 2));
    GPIOA_MODER |= (0x1UL << (5 * 2));
}

int main(void)
{
    init_led();

    while (1) {
        GPIOA_BSRR = (1UL << 5);          /* LD2 ON  */
        delay_ms(500);
        GPIOA_BSRR = (1UL << (5 + 16));   /* LD2 OFF */
        delay_ms(500);
    }
}
