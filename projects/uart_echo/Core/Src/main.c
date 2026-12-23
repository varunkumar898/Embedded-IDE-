#include <stdint.h>
#include <stddef.h>

/* Minimal STM32F103C8T6 register definitions (8 MHz HSI default clock) */
#define RCC_BASE      0x40021000UL
#define RCC_APB2ENR   (*(volatile uint32_t *)(RCC_BASE + 0x18UL))

#define GPIOA_BASE    0x40010800UL
#define GPIOA_CRH     (*(volatile uint32_t *)(GPIOA_BASE + 0x04UL))

#define USART1_BASE   0x40013800UL
#define USART1_SR     (*(volatile uint32_t *)(USART1_BASE + 0x00UL))
#define USART1_DR     (*(volatile uint32_t *)(USART1_BASE + 0x04UL))
#define USART1_BRR    (*(volatile uint32_t *)(USART1_BASE + 0x08UL))
#define USART1_CR1    (*(volatile uint32_t *)(USART1_BASE + 0x0CUL))

#define RCC_APB2ENR_IOPAEN   (1UL << 2)
#define RCC_APB2ENR_USART1EN (1UL << 14)

#define USART_SR_RXNE (1UL << 5)
#define USART_SR_TXE  (1UL << 7)
#define USART_CR1_RE  (1UL << 2)
#define USART_CR1_TE  (1UL << 3)
#define USART_CR1_UE  (1UL << 13)

static void usart1_init_115200_8n1(void) {
    /* Enable GPIOA and USART1 clocks */
    RCC_APB2ENR |= RCC_APB2ENR_IOPAEN | RCC_APB2ENR_USART1EN;

    /* PA9 (TX): Alternate Function Push-Pull 50 MHz (MODE=11, CNF=10 -> 0xB) */
    /* PA10 (RX): Floating Input (MODE=00, CNF=01 -> 0x4) */
    uint32_t crh = GPIOA_CRH;
    crh &= ~((0xFUL << 4) | (0xFUL << 8));
    crh |= (0xBUL << 4) | (0x4UL << 8);
    GPIOA_CRH = crh;

    /* 8 MHz / 115200 = 69.444 -> mantissa 4, fraction 5 -> 0x0045 */
    USART1_BRR = 0x0045UL;
    USART1_CR1 = USART_CR1_UE | USART_CR1_TE | USART_CR1_RE;
}

static void usart1_putc(char c) {
    while ((USART1_SR & USART_SR_TXE) == 0U) {}
    USART1_DR = (uint8_t)c;
}

static void usart1_puts(const char *s) {
    while (*s != '\0') {
        usart1_putc(*s++);
    }
}

static char usart1_getc(void) {
    while ((USART1_SR & USART_SR_RXNE) == 0U) {}
    return (char)(USART1_DR & 0xFFU);
}

static int str_eq(const char *a, const char *b) {
    while (*a != '\0' && *b != '\0') {
        if (*a != *b) {
            return 0;
        }
        a++;
        b++;
    }
    return (*a == '\0' && *b == '\0');
}

int main(void) {
    char line[128];
    size_t len = 0;

    usart1_init_115200_8n1();
    usart1_puts("READY STM32F103C8T6\r\n");

    for (;;) {
        char c = usart1_getc();
        if (c == '\r' || c == '\n') {
            if (len > 0) {
                line[len] = '\0';
                if (str_eq(line, "PING")) {
                    usart1_puts("PONG\r\n");
                } else {
                    usart1_puts(line);
                    usart1_puts("\r\n");
                }
                len = 0;
            }
        } else if (len + 1 < sizeof(line)) {
            line[len++] = c;
        }
    }
}
