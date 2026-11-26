/*
 * Embedded IDE Generated Project: test bing light
 * Target: STM32F103C8 (Cortex-M3)
 */
#include <stdint.h>
#include <stdbool.h>

static volatile uint32_t counter = 0;

void SysTick_Handler(void) {
    counter++;
}

int main(void) {
    /* Setup LED GPIO and clock */
    while (1) {
        counter++;
        for (volatile int i = 0; i < 100000; i++) {
            __asm__("nop");
        }
    }
    return 0;
}
