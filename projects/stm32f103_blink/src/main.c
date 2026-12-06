/*
 * stm32f103_blink — minimal LED blink for a bare STM32F103C8T6 (Blue Pill)
 *
 * Target : Cortex-M3, 64 KB flash @ 0x08000000, 20 KB RAM @ 0x20000000
 * LED    : PC13, active LOW (LOW = ON, HIGH = OFF) on the standard Blue Pill.
 *          If your board/clone routes the LED elsewhere or drives it active
 *          HIGH, adjust LED_PIN / LED_ON / LED_OFF below.
 * UART   : USART1 TX = PA9, 115200 8N1 (prints a boot banner and a tick per
 *          blink so the serial monitor can be checked after flashing).
 *
 * Framework note: no STM32Cube HAL/F1 driver sources are present in this
 * workspace and the project generator emits bare-metal CMSIS startup +
 * register-level code for STM32F1. This is therefore the bare-metal
 * equivalent of a HAL_Delay() blink, not a HAL build.
 *
 * Timing: delay() is a simple calibrated busy-loop on the 8 MHz default HSI.
 * It is not cycle-accurate; it only makes the LED visibly blink.
 */

#include <stdint.h>

/* --- Register definitions (STM32F103, RM0008) --------------------------- */
#define RCC_APB2ENR   (*(volatile uint32_t *)0x40021018UL)
#define GPIOA_CRH     (*(volatile uint32_t *)0x40010804UL)
#define GPIOC_CRH     (*(volatile uint32_t *)0x40011004UL)
#define GPIOC_BSRR    (*(volatile uint32_t *)0x40011010UL)

#define USART1_SR     (*(volatile uint32_t *)0x40013800UL)
#define USART1_DR     (*(volatile uint32_t *)0x40013804UL)
#define USART1_BRR    (*(volatile uint32_t *)0x40013808UL)
#define USART1_CR1    (*(volatile uint32_t *)0x4001380CUL)

#define RCC_APB2ENR_IOPAEN   (1UL << 2)
#define RCC_APB2ENR_IOPCEN   (1UL << 4)
#define RCC_APB2ENR_USART1EN (1UL << 14)

#define USART_SR_TXE   (1UL << 7)
#define USART_CR1_UE   (1UL << 13)
#define USART_CR1_TE   (1UL << 3)

#define LED_PIN 13
/* Active-low LED: reset the pin to drive it LOW (ON), set it to drive HIGH (OFF). */
#define LED_ON()  (GPIOC_BSRR = (1UL << (LED_PIN + 16)))
#define LED_OFF() (GPIOC_BSRR = (1UL << LED_PIN))

/* --- Helpers ------------------------------------------------------------ */
static void delay(volatile uint32_t loops)
{
    while (loops--) {
        __asm__ volatile ("nop");
    }
}

static void uart_putc(char c)
{
    while (!(USART1_SR & USART_SR_TXE)) {
        /* wait for transmit register empty */
    }
    USART1_DR = (uint32_t)(uint8_t)c;
}

static void uart_puts(const char *s)
{
    while (*s) {
        uart_putc(*s++);
    }
}

static void uart_put_u32(uint32_t value)
{
    char buf[11];
    int i = 0;

    if (value == 0) {
        uart_putc('0');
        return;
    }
    while (value > 0 && i < (int)sizeof(buf)) {
        buf[i++] = (char)('0' + (value % 10));
        value /= 10;
    }
    while (i-- > 0) {
        uart_putc(buf[i]);
    }
}

static void board_init(void)
{
    /* Enable GPIOC (LED) and GPIOA (USART1 TX) and USART1 clocks. */
    RCC_APB2ENR |= RCC_APB2ENR_IOPCEN | RCC_APB2ENR_IOPAEN | RCC_APB2ENR_USART1EN;

    /* PC13: output push-pull, 2 MHz (CRH[23:20] = 0b0010). */
    GPIOC_CRH &= ~(0xFUL << 20);
    GPIOC_CRH |=  (0x2UL << 20);
    LED_OFF();

    /* PA9: alternate-function push-pull, 50 MHz (CRH[7:4] = 0b1011). */
    GPIOA_CRH &= ~(0xFUL << 4);
    GPIOA_CRH |=  (0xBUL << 4);

    /* USART1: 115200 baud from 8 MHz HSI (USARTDIV = 8e6 / (16 * 115200) ~= 4.34). */
    USART1_BRR = 0x45;
    USART1_CR1 = USART_CR1_UE | USART_CR1_TE;
}

int main(void)
{
    uint32_t tick = 0;

    board_init();
    uart_puts("stm32f103_blink: alive (PC13 active-low, USART1 115200 8N1)\r\n");

    for (;;) {
        LED_ON();
        uart_puts("tick ");
        uart_put_u32(tick++);
        uart_puts("\r\n");
        delay(400000);

        LED_OFF();
        delay(400000);
    }
}
