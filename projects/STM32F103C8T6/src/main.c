/* Bare-metal firmware for STM32F401RE */
#include <stdint.h>

int main(void) {
    volatile uint32_t count = 0;
    while (1) {
        count++;
    }
}
