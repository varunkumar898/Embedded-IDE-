/**
 * STM32F103C8 (Blue Pill) Bare-Metal Firmware
 *
 * Target: Cortex-M3 (thumbv7m-none-eabi, no FPU)
 * Flash: 64 KB at 0x08000000 | RAM: 20 KB at 0x20000000
 *
 * Hardware connections:
 * - Onboard LED: PC13 (Active LOW: LOW = ON, HIGH = OFF)
 * - USART1 TX: PA9 (115200 8N1)
 * - USART1 RX: PA10 (115200 8N1)
 *
 * Reference: ST RM0008 Reference Manual (DocID 13902 Rev 17)
 */

#include <stdint.h>
#include <stdbool.h>

/* ============================================================================
 * Memory-Mapped Peripheral Registers (RM0008)
 * ============================================================================ */

/* Reset and Clock Control (RCC) - Section 7.3 */
#define RCC_BASE            0x40021000UL
#define RCC_CR              (*(volatile uint32_t *)(RCC_BASE + 0x00))
#define RCC_CFGR            (*(volatile uint32_t *)(RCC_BASE + 0x04))
#define RCC_APB2ENR         (*(volatile uint32_t *)(RCC_BASE + 0x18))
#define RCC_APB1ENR         (*(volatile uint32_t *)(RCC_BASE + 0x1C))

/* RCC_APB2ENR Bit Definitions - Section 7.3.7 */
#define RCC_APB2ENR_IOPAEN  (1UL << 2)   /* Bit 2: I/O port A clock enable */
#define RCC_APB2ENR_IOPCEN  (1UL << 4)   /* Bit 4: I/O port C clock enable */
#define RCC_APB2ENR_USART1EN (1UL << 14) /* Bit 14: USART1 clock enable */

/* General-Purpose I/O (GPIO) - Section 9.2 */
#define GPIOA_BASE          0x40010800UL
#define GPIOA_CRL           (*(volatile uint32_t *)(GPIOA_BASE + 0x00))
#define GPIOA_CRH           (*(volatile uint32_t *)(GPIOA_BASE + 0x04))
#define GPIOA_IDR           (*(volatile uint32_t *)(GPIOA_BASE + 0x08))
#define GPIOA_ODR           (*(volatile uint32_t *)(GPIOA_BASE + 0x0C))
#define GPIOA_BSRR          (*(volatile uint32_t *)(GPIOA_BASE + 0x10))

#define GPIOC_BASE          0x40011000UL
#define GPIOC_CRL           (*(volatile uint32_t *)(GPIOC_BASE + 0x00))
#define GPIOC_CRH           (*(volatile uint32_t *)(GPIOC_BASE + 0x04))
#define GPIOC_IDR           (*(volatile uint32_t *)(GPIOC_BASE + 0x08))
#define GPIOC_ODR           (*(volatile uint32_t *)(GPIOC_BASE + 0x0C))
#define GPIOC_BSRR          (*(volatile uint32_t *)(GPIOC_BASE + 0x10))
#define GPIOC_BRR           (*(volatile uint32_t *)(GPIOC_BASE + 0x14))

/* Universal Synchronous/Asynchronous Receiver Transmitter (USART) - Section 27.6 */
#define USART1_BASE         0x40013800UL
#define USART1_SR           (*(volatile uint32_t *)(USART1_BASE + 0x00))
#define USART1_DR           (*(volatile uint32_t *)(USART1_BASE + 0x04))
#define USART1_BRR          (*(volatile uint32_t *)(USART1_BASE + 0x08))
#define USART1_CR1          (*(volatile uint32_t *)(USART1_BASE + 0x0C))

/* USART_SR Bit Definitions - Section 27.6.1 */
#define USART_SR_TXE        (1UL << 7)   /* Transmit data register empty */
#define USART_SR_RXNE       (1UL << 5)   /* Read data register not empty */

/* USART_CR1 Bit Definitions - Section 27.6.4 */
#define USART_CR1_UE        (1UL << 13)  /* USART enable */
#define USART_CR1_TE        (1UL << 3)   /* Transmitter enable */
#define USART_CR1_RE        (1UL << 2)   /* Receiver enable */

/* ============================================================================
 * Helper Functions
 * ============================================================================ */

static void delay_cycles(volatile uint32_t cycles) {
    while (cycles > 0) {
        __asm__ volatile ("nop");
        cycles--;
    }
}

static void usart1_putc(char c) {
    while (!(USART1_SR & USART_SR_TXE)) {
        /* Wait for TX buffer empty */
    }
    USART1_DR = (uint32_t)c;
}

static void usart1_puts(const char *str) {
    while (*str) {
        usart1_putc(*str++);
    }
}

static int usart1_has_data(void) {
    return (USART1_SR & USART_SR_RXNE) != 0;
}

static char usart1_getc(void) {
    while (!usart1_has_data()) {
        /* Wait for RX data */
    }
    return (char)(USART1_DR & 0xFF);
}

/**
 * Format float sensor value using fixed-point integer (value * 100).
 * Formats sign, integer part, '.', and 2 decimal digits without pulling in heavy float stdio.
 */
static void format_fixed_point_2dp(int32_t val_x100, char *out_buf) {
    char *ptr = out_buf;
    if (val_x100 < 0) {
        *ptr++ = '-';
        val_x100 = -val_x100;
    }
    int32_t integer_part = val_x100 / 100;
    int32_t frac_part = val_x100 % 100;

    char int_buf[12];
    int int_idx = 0;
    if (integer_part == 0) {
        int_buf[int_idx++] = '0';
    } else {
        while (integer_part > 0) {
            int_buf[int_idx++] = '0' + (integer_part % 10);
            integer_part /= 10;
        }
    }
    while (int_idx > 0) {
        *ptr++ = int_buf[--int_idx];
    }

    *ptr++ = '.';
    *ptr++ = '0' + (frac_part / 10);
    *ptr++ = '0' + (frac_part % 10);
    *ptr = '\0';
}

/* ============================================================================
 * Hardware Initialization
 * ============================================================================ */

static void init_hardware(void) {
    /* 1. Enable peripheral clocks for GPIOA, GPIOC, and USART1 */
    RCC_APB2ENR |= (RCC_APB2ENR_IOPCEN | RCC_APB2ENR_IOPAEN | RCC_APB2ENR_USART1EN);

    /* 2. Configure PC13 as Output push-pull, 2MHz (RM0008 Section 9.2.2)
     * MODE13 = 10 (Output 2MHz), CNF13 = 00 (General purpose push-pull) -> 0x2
     */
    GPIOC_CRH &= ~(0xFUL << 20); /* Clear bits 20..23 */
    GPIOC_CRH |=  (0x2UL << 20); /* Set MODE13=0b10, CNF13=0b00 */

    /* Initially turn OFF LED (PC13 HIGH = OFF) */
    GPIOC_BSRR = (1UL << 13);

    /* 3. Configure PA9 (USART1_TX) and PA10 (USART1_RX) (RM0008 Section 9.2.2)
     * PA9:  Alternate function output push-pull, 50MHz -> MODE=11, CNF=10 (0x0B)
     * PA10: Input floating -> MODE=00, CNF=01 (0x04)
     */
    GPIOA_CRH &= ~((0xFUL << 4) | (0xFUL << 8)); /* Clear PA9 and PA10 */
    GPIOA_CRH |=  ((0xBUL << 4) | (0x4UL << 8));  /* PA9: AF-PP 50MHz, PA10: Float IN */

    /* 4. Configure USART1 Baud Rate to 115200 (RM0008 Section 27.3.4)
     * With 8MHz HSI clock: 8,000,000 / (16 * 115200) = 4.3402
     * Mantissa = 4, Fraction = 0.3402 * 16 = 5.44 => 5 => BRR = 0x45
     */
    USART1_BRR = 0x45;

    /* 5. Enable USART1, Transmitter and Receiver */
    USART1_CR1 = (USART_CR1_UE | USART_CR1_TE | USART_CR1_RE);
}

/* ============================================================================
 * Main Loop
 * ============================================================================ */

int main(void) {
    init_hardware();

    /* Announce startup */
    usart1_puts("STM32F103C8 Blue Pill Initialized\r\n");

    char rx_buf[16];
    uint32_t rx_idx = 0;

    while (1) {
        /* Check for incoming bytes from IDE Monitor Send */
        while (usart1_has_data()) {
            char c = usart1_getc();
            if (c == '\r' || c == '\n') {
                rx_buf[rx_idx] = '\0';
                if (rx_idx > 0) {
                    if (rx_buf[0] == 'P' && rx_buf[1] == 'I' && rx_buf[2] == 'N' && rx_buf[3] == 'G') {
                        usart1_puts("PONG\r\n");
                    } else {
                        usart1_puts("ECHO: ");
                        usart1_puts(rx_buf);
                        usart1_puts("\r\n");
                    }
                }
                rx_idx = 0;
            } else if (rx_idx < sizeof(rx_buf) - 1) {
                rx_buf[rx_idx++] = c;
            }
        }

        /* Blink PC13 LED (Active LOW: 0 = ON, 1 = OFF) */
        GPIOC_BSRR = (1UL << 29); /* Set BR13: Pin LOW (LED ON) */
        delay_cycles(400000);

        GPIOC_BSRR = (1UL << 13); /* Set BS13: Pin HIGH (LED OFF) */
        delay_cycles(400000);

        /* Print periodic 1Hz heartbeat message */
        usart1_puts("HELLO\r\n");
    }

    return 0;
}
